//! `auto`: the catalog in use (`config.toml` or the built-in list), whether each of its
//! workers can run now, and the choice of one. The rules themselves are in
//! `mandor_core::router`; this module does the IO around them.

use std::fs;
use std::io::ErrorKind as IoKind;
use std::path::{Path, PathBuf};

use mandor_adapters::{BuildCtx, adapter_for, experimental_enabled};
use mandor_core::catalog::{CONFIG_FILE, Catalog, CatalogWorker, Price};
use mandor_core::policy;
use mandor_core::prompt::PROMPT_VERSION;
use mandor_core::router::{self, Candidate, HISTORY_DAYS, History, Route};
use mandor_core::{
    ApplyMode, AuthMode, CliId, CostSource, ErrorKind, MandorError, SPEC_SCHEMA, SpendingGuard,
    SpendingMode, TaskKind, TaskSpec, Timeouts, TokenSplit, WorkerResult,
};
use mandor_store::HistoryRow;

use crate::{
    DATA_DIR_VAR, Runner, experimental_error, not_on_path_error, now_unix, recursion_error,
};

/// A worker chosen by [`Runner::route`].
#[derive(Debug, Clone)]
pub struct Routed {
    pub cli: CliId,
    pub model: Option<String>,
    pub auth: AuthMode,
    pub route: Route,
}

impl Runner {
    /// Where `config.toml` is, whether it exists or not. With `MANDOR_DATA_DIR` it is in
    /// that folder, so a portable setup stays in one place.
    pub fn config_path(&self) -> Option<PathBuf> {
        let dir = match self.host.non_empty(DATA_DIR_VAR) {
            Some(d) => PathBuf::from(d),
            None => directories::ProjectDirs::from("dev", "kele", "mandor")?
                .config_dir()
                .to_path_buf(),
        };
        Some(dir.join(CONFIG_FILE))
    }

    /// The catalog in use. Read on every call, so an edit counts without a restart. A file
    /// that cannot be used is an error: it is never replaced by the built-in list.
    pub fn catalog(&self) -> Result<Catalog, MandorError> {
        let Some(path) = self.config_path() else {
            return Ok(Catalog::built_in());
        };
        let failed = |reason: String| {
            MandorError::new(ErrorKind::Config, format!("{}: {reason}", path.display()))
        };
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == IoKind::NotFound => return Ok(Catalog::built_in()),
            Err(e) => return Err(failed(e.to_string())),
        };
        let text = String::from_utf8(bytes).map_err(|_| failed("not UTF-8 text".into()))?;
        Catalog::parse(&text).map_err(|e| failed(e.message))
    }

    /// Picks the worker for a task that names none. Reads files and `state.db`: call it
    /// from a blocking thread.
    pub fn route(
        &self,
        kind: TaskKind,
        allow_experimental: bool,
        spending: SpendingGuard,
    ) -> Result<Routed, MandorError> {
        if self.inside_worker() {
            return Err(recursion_error());
        }
        self.next_worker(kind, 1, &[], None, allow_experimental, spending)
    }

    /// The worker that takes over a task, of at least `min_tier` and none of `used`. With
    /// `other_than`, the workers on other CLIs are asked first. Reads files and
    /// `state.db`, like [`Runner::route`].
    pub(crate) fn next_worker(
        &self,
        kind: TaskKind,
        min_tier: u8,
        used: &[String],
        other_than: Option<CliId>,
        allow_experimental: bool,
        spending: SpendingGuard,
    ) -> Result<Routed, MandorError> {
        let catalog = self.catalog()?;
        let min_tier = min_tier.max(catalog.min_tier(kind));
        let rows = self.history_rows(kind);
        let candidates: Vec<Candidate<'_>> = catalog
            .workers
            .iter()
            .filter(|worker| !used.contains(&worker.id))
            .map(|worker| Candidate {
                worker,
                blocked: spending
                    .check(worker.cli, worker.auth, false, || worker.price.is_some())
                    .err()
                    .map(|e| e.message)
                    .or_else(|| self.blocked(worker, kind, allow_experimental)),
                history: history_of(worker, &rows),
            })
            .collect();
        let elsewhere: Vec<Candidate<'_>> = candidates
            .iter()
            .filter(|c| other_than.is_some_and(|cli| c.worker.cli != cli))
            .cloned()
            .collect();
        let (worker, route) = match router::choose(kind, min_tier, &elsewhere) {
            Ok((index, route)) => (elsewhere[index].worker, route),
            Err(_) => {
                let (index, route) = router::choose(kind, min_tier, &candidates)?;
                (candidates[index].worker, route)
            }
        };
        Ok(Routed {
            cli: worker.cli,
            model: worker.model.clone(),
            auth: worker.auth,
            route,
        })
    }

    /// A CLI or local MCP server may run without the desktop process. Read only its
    /// saved folder guards, never team credentials. An explicit MCP cwd cannot shed
    /// the restrictions of the folder the server was started in.
    pub fn spending_for(
        &self,
        mode: SpendingMode,
        cwd: &Path,
        source: Option<&Path>,
    ) -> Result<SpendingGuard, MandorError> {
        #[derive(serde::Deserialize)]
        struct Folders {
            #[serde(default)]
            projects: Vec<Folder>,
        }
        #[derive(serde::Deserialize)]
        struct Folder {
            path: PathBuf,
            #[serde(default)]
            spending: SpendingMode,
        }
        let mut guard = SpendingGuard::from(mode);
        let Some(dir) = self.data_dir() else {
            return Ok(guard);
        };
        let failed = || {
            MandorError::new(
                ErrorKind::Config,
                "cannot read folder spending guards from app.json",
            )
        };
        let data = match fs::read(dir.join("app.json")) {
            Ok(data) => data,
            Err(e) if e.kind() == IoKind::NotFound => return Ok(guard),
            Err(_) => return Err(failed()),
        };
        let saved: Folders = serde_json::from_slice(&data).map_err(|_| failed())?;
        if !saved
            .projects
            .iter()
            .any(|p| p.spending != SpendingMode::Automatic)
        {
            return Ok(guard);
        }
        // Match the app's component-wise, case-insensitive Windows folder comparison.
        let canonical = |path: &Path| {
            fs::canonicalize(path).map(|p| {
                if cfg!(windows) {
                    PathBuf::from(p.to_string_lossy().to_lowercase())
                } else {
                    p
                }
            })
        };
        let target = canonical(cwd).map_err(|_| failed())?;
        let source = source
            .filter(|p| *p != cwd)
            .map(canonical)
            .transpose()
            .map_err(|_| failed())?;
        for folder in saved.projects {
            if folder.spending == SpendingMode::Automatic {
                continue;
            }
            let path = match canonical(&folder.path) {
                Ok(path) => path,
                Err(e) if e.kind() == IoKind::NotFound => continue,
                Err(_) => return Err(failed()),
            };
            if target.starts_with(&path) || source.as_ref().is_some_and(|p| p.starts_with(&path)) {
                guard.restrict(folder.spending);
            }
        }
        Ok(guard)
    }

    /// The catalog price of the worker that `spec` asks for, when it is paid per token.
    pub(crate) fn price_of(&self, spec: &TaskSpec) -> Result<Option<Price>, MandorError> {
        // The catalog's prices are of the official providers.
        if spec.auth != AuthMode::ApiKey || spec.provider.is_some() {
            return Ok(None);
        }
        Ok(self
            .catalog()?
            .workers
            .iter()
            .find(|w| w.cli == spec.cli && w.auth == AuthMode::ApiKey && w.model == spec.model)
            .and_then(|w| w.price))
    }

    /// Gives a run whose CLI reported tokens but no cost the price of its worker in the
    /// catalog. Only an API key is paid per token, and a reported cost always wins. The
    /// price is the one of the model that was asked for, not of the name the CLI reports.
    pub(crate) fn price_result(&self, spec: &TaskSpec, result: &mut WorkerResult) {
        if spec.auth != AuthMode::ApiKey
            || result.usage.cost_usd.is_some()
            || !result.usage_by_model.is_empty()
        {
            return;
        }
        let tokens = TokenSplit::of(spec.cli, &result.usage);
        if tokens.total().is_none() {
            return;
        }
        let price = match self.price_of(spec) {
            Ok(price) => price,
            Err(e) => {
                // The work is done; a broken file must not turn it into a failure.
                result
                    .warnings
                    .push(format!("no price used: {}", e.message));
                return;
            }
        };
        if let Some(cost) = price.and_then(|price| price.cost(&tokens)) {
            result.usage.cost_usd = Some(cost);
            result.usage.cost_source = CostSource::Catalog;
        }
    }

    /// Why `worker` cannot run a task of `kind` now; `None` when it is ready. It checks
    /// what a run checks, in the same order, without starting or creating anything.
    pub(crate) fn blocked(
        &self,
        worker: &CatalogWorker,
        kind: TaskKind,
        allow_experimental: bool,
    ) -> Option<String> {
        self.check_ready(worker, kind, allow_experimental)
            .err()
            .map(|e| e.message)
    }

    fn check_ready(
        &self,
        worker: &CatalogWorker,
        kind: TaskKind,
        allow_experimental: bool,
    ) -> Result<(), MandorError> {
        let host = &self.host;
        policy::check(worker.cli, worker.auth, self.policy_ctx(now_unix()))?;
        let adapter = adapter_for(worker.cli)?;
        if adapter.experimental() && !allow_experimental && !experimental_enabled(host, worker.cli)
        {
            return Err(experimental_error(worker.cli));
        }
        let cwd = std::env::current_dir().unwrap_or_default();
        if mandor_proc::resolve_program(adapter.program(), host.get("PATH"), Path::new(&cwd))
            .is_none()
        {
            return Err(not_on_path_error(worker.cli, adapter.program()));
        }
        // Building does no IO and says exactly what is missing, for example the one key
        // that a model needs. The folders it asks for are only made by a real run.
        let probe = TaskSpec {
            notes: vec![],
            rules: vec![],
            schema: SPEC_SCHEMA.into(),
            task_id: "probe".into(),
            goal: "probe".into(),
            kind,
            cli: worker.cli,
            model: worker.model.clone(),
            effort: None,
            auth: worker.auth,
            cwd: ".".into(),
            scope: vec![],
            accept: None,
            apply: ApplyMode::default(),
            timeouts: Timeouts::default(),
            prompt_version: PROMPT_VERSION.into(),
            resume: None,
            budget_usd: None,
            context: vec![],
            role: None,
            agent: None,
            provider: None,
            images: vec![],
        };
        let data_dir = self.data_dir.clone().unwrap_or_default();
        adapter.build(&probe, "", &BuildCtx::new(host, &data_dir))?;
        Ok(())
    }

    /// The finished tasks of `kind` in the history window. Without a store there is none.
    fn history_rows(&self, kind: TaskKind) -> Vec<HistoryRow> {
        let Some(store) = &self.store else {
            return vec![];
        };
        let since = now_unix() - HISTORY_DAYS * 86_400;
        store
            .call_sync(|s| s.worker_history(kind, since).ok())
            .unwrap_or_default()
    }
}

/// The history of one catalog worker: the row with its CLI, login and requested model. No
/// model matches only no model, so a row nobody lists belongs to nobody.
fn history_of(worker: &CatalogWorker, rows: &[HistoryRow]) -> History {
    rows.iter()
        .find(|r| {
            r.cli == worker.cli.as_str()
                && r.auth_mode == worker.auth.as_str()
                && r.model == worker.model
        })
        .map_or_else(History::default, |r| History {
            passed: r.passed,
            failed: r.failed,
            cost_usd: r
                .cost_usd
                .filter(|_| r.cost_tasks > 0)
                .map(|sum| sum / r.cost_tasks as f64),
        })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mandor_adapters::HostEnv;
    use mandor_adapters::env::DEPTH_VAR;
    use mandor_core::Usage;
    use mandor_core::catalog::ValueSource;
    use mandor_store::Origin;

    use super::*;
    use crate::{TaskRequest, build_result};

    /// A runner over `data`, which also holds `config.toml`. `PATH` is an empty folder.
    fn runner(data: &Path, extra: &[(&str, &str)]) -> Runner {
        let empty = data.join("empty-path");
        fs::create_dir_all(&empty).expect("mkdir");
        let mut vars = vec![
            (
                DATA_DIR_VAR.to_string(),
                data.to_string_lossy().into_owned(),
            ),
            ("PATH".to_string(), empty.to_string_lossy().into_owned()),
        ];
        vars.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        Runner::new(HostEnv::from_pairs(vars))
    }

    fn write_config(data: &Path, text: impl AsRef<[u8]>) {
        fs::write(data.join(CONFIG_FILE), text).expect("write config");
    }

    fn request(cwd: &Path, cli: CliId, model: Option<&str>, auth: AuthMode) -> TaskRequest {
        TaskRequest {
            goal: "Look around".into(),
            kind: TaskKind::Explore,
            cli,
            model: model.map(str::to_string),
            effort: None,
            auth,
            cwd: Some(cwd.to_path_buf()),
            timeouts: Timeouts::default(),
            origin: Origin::Run,
            allow_experimental: false,
            scope: vec![],
            accept: None,
            apply: ApplyMode::Auto,
            setup: None,
            route: None,
            spending: SpendingGuard::default(),
            budget_usd: None,
            context: vec![],
            role: None,
            provider: None,
        }
    }

    #[test]
    fn config_is_in_the_data_folder_when_it_is_set() {
        let data = tempfile::tempdir().expect("tempdir");
        let r = runner(data.path(), &[]);
        assert_eq!(r.config_path(), Some(data.path().join("config.toml")));
    }

    #[test]
    fn a_missing_file_is_the_built_in_catalog_and_a_bad_one_is_an_error() {
        let data = tempfile::tempdir().expect("tempdir");
        let r = runner(data.path(), &[]);
        assert_eq!(r.catalog().expect("built in"), Catalog::built_in());

        let path = data.path().join(CONFIG_FILE).display().to_string();
        write_config(data.path(), "[[workers]]\nid = \n");
        let err = r.catalog().expect_err("broken");
        assert_eq!(err.kind, ErrorKind::Config);
        assert!(
            err.message.starts_with(&format!("{path}: line 2: ")),
            "{}",
            err.message
        );
        assert!(!err.message.contains('\n'), "{}", err.message);

        write_config(data.path(), [0xff, 0xfe, 0x00]);
        let err = r.catalog().expect_err("not UTF-8");
        assert_eq!(err.kind, ErrorKind::Config);
        assert_eq!(err.message, format!("{path}: not UTF-8 text"));

        write_config(
            data.path(),
            "[[workers]]\nid = \"mine\"\ncli = \"codex\"\ntier = 1\ngood_at = [\"explore\"]\n",
        );
        let c = r.catalog().expect("valid file");
        assert_eq!(c.workers_source, ValueSource::ConfigFile);
        assert_eq!(c.workers.len(), 1);
        assert_eq!(c.workers[0].id, "mine");
    }

    #[tokio::test]
    async fn history_goes_to_the_worker_with_the_same_model() {
        let data = tempfile::tempdir().expect("tempdir");
        let work = tempfile::tempdir().expect("tempdir");
        let r = runner(data.path(), &[]);
        // Tasks made now, so the 14 day window does not depend on the date of the test.
        for model in [Some("gpt-5"), Some("gpt-5"), None, Some("unlisted")] {
            let task = r.prepare(request(work.path(), CliId::Codex, model, AuthMode::ApiKey));
            let mut result = build_result(
                &task,
                Err(MandorError::new(ErrorKind::WorkerError, "it failed")),
                Duration::ZERO,
            );
            if model.is_none() {
                result.status = mandor_core::RunStatus::Ok;
                result.error = None;
            }
            let store = r.store.as_ref().expect("store");
            store
                .call_sync(|s| s.finish(&result, &Default::default()).ok())
                .expect("finish");
        }

        let rows = r.history_rows(TaskKind::Explore);
        let worker = |model: Option<&str>| {
            let mut w = Catalog::built_in()
                .workers
                .into_iter()
                .find(|w| w.cli == CliId::Codex)
                .expect("codex");
            w.model = model.map(str::to_string);
            history_of(&w, &rows)
        };
        assert_eq!(
            (worker(Some("gpt-5")).passed, worker(Some("gpt-5")).failed),
            (0, 2)
        );
        assert_eq!((worker(None).passed, worker(None).failed), (1, 0));
        assert_eq!(worker(Some("other")), History::default());
        assert!(r.history_rows(TaskKind::Review).is_empty());
    }

    #[test]
    fn route_inside_a_worker_is_refused() {
        let data = tempfile::tempdir().expect("tempdir");
        let r = runner(data.path(), &[(DEPTH_VAR, "1")]);
        let err = r
            .route(TaskKind::Explore, false, SpendingGuard::default())
            .expect_err("recursion");
        assert_eq!(err.kind, ErrorKind::Recursion);
    }

    #[test]
    fn route_says_which_program_is_missing() {
        let data = tempfile::tempdir().expect("tempdir");
        let r = runner(data.path(), &[("ANTHROPIC_API_KEY", "test-key")]);
        let err = r
            .route(TaskKind::Explore, false, SpendingGuard::default())
            .expect_err("no worker");
        assert_eq!(err.kind, ErrorKind::NoWorker);
        assert!(
            err.message.contains("(claude) is not on PATH"),
            "{}",
            err.message
        );
    }

    const PRICED: &str = "[[workers]]\nid = \"codex-api\"\ncli = \"codex\"\nmodel = \"gpt-5\"\ntier = 2\ngood_at = [\"explore\"]\nprice = { input = 1.25, output = 10.0, cached_input = 0.125 }\n";

    /// The result of a run that reported tokens, priced by `r`.
    fn priced(r: &Runner, model: &str, auth: AuthMode, reported: Option<f64>) -> WorkerResult {
        let work = tempfile::tempdir().expect("tempdir");
        let task = r.prepare(request(work.path(), CliId::Codex, Some(model), auth));
        let mut result = build_result(
            &task,
            Err(MandorError::new(ErrorKind::WorkerError, "it failed")),
            Duration::ZERO,
        );
        result.usage = Usage {
            input_tokens: Some(18_200),
            cache_read_tokens: Some(12_000),
            output_tokens: Some(640),
            cost_usd: reported,
            cost_source: if reported.is_some() {
                CostSource::Reported
            } else {
                CostSource::Unknown
            },
            ..Usage::default()
        };
        r.price_result(&task.spec, &mut result);
        result
    }

    #[test]
    fn the_catalog_price_fills_a_missing_cost() {
        let data = tempfile::tempdir().expect("tempdir");
        write_config(data.path(), PRICED);
        let r = runner(data.path(), &[]);

        let result = priced(&r, "gpt-5", AuthMode::ApiKey, None);
        let cost = result.usage.cost_usd.expect("priced");
        assert!((cost - 0.015_65).abs() < 1e-12, "{cost}");
        assert_eq!(result.usage.cost_source, CostSource::Catalog);
        assert!(result.warnings.is_empty());

        let subscription = priced(&r, "gpt-5", AuthMode::Subscription, None);
        assert_eq!(subscription.usage.cost_usd, None);
        let reported = priced(&r, "gpt-5", AuthMode::ApiKey, Some(0.5));
        assert_eq!(reported.usage.cost_usd, Some(0.5));
        assert_eq!(reported.usage.cost_source, CostSource::Reported);
        let other = priced(&r, "gpt-5-mini", AuthMode::ApiKey, None);
        assert_eq!(other.usage.cost_usd, None);
        assert_eq!(other.usage.cost_source, CostSource::Unknown);
    }

    #[test]
    fn a_broken_file_only_warns_about_the_price() {
        let data = tempfile::tempdir().expect("tempdir");
        write_config(data.path(), "nonsense");
        let r = runner(data.path(), &[]);

        let result = priced(&r, "gpt-5", AuthMode::ApiKey, None);
        assert_eq!(result.usage.cost_usd, None);
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].starts_with("no price used: "),
            "{}",
            result.warnings[0]
        );
        assert!(result.warnings[0].contains("config.toml"));
    }

    #[test]
    fn the_workers_report_lists_the_catalog() {
        let data = tempfile::tempdir().expect("tempdir");
        let r = runner(data.path(), &[]);
        let catalog = r.workers_report().catalog;
        assert_eq!(catalog.source, ValueSource::BuiltIn);
        assert_eq!(catalog.error, None);
        assert_eq!(catalog.workers.len(), 4);
        assert!(catalog.workers.iter().all(|w| !w.ready));
        assert!(
            catalog.workers[0]
                .reason
                .as_deref()
                .is_some_and(|m| m.contains("not on PATH"))
        );

        write_config(data.path(), "nonsense");
        let catalog = r.workers_report().catalog;
        assert_eq!(catalog.source, ValueSource::ConfigFile);
        assert!(catalog.workers.is_empty());
        assert!(catalog.error.is_some_and(|m| m.contains("config.toml")));
        assert_eq!(
            catalog.path,
            Some(data.path().join(CONFIG_FILE).display().to_string())
        );
    }
}
