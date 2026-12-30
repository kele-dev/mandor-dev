# Rules for coding agents

## Commits

Use semantic commit messages (Conventional Commits) for every commit:

```text
<type>(<scope>): <subject>
```

- Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
- The scope is optional and names the part that changed, for example `app`, `cli`, `runner`, `proc` or `store`.
- Write the subject in English, in the imperative, starting in lowercase and without a period at the end.
- Say in the body why the change is needed, when the subject does not make it clear.
- Mark a breaking change with `!` before the colon and a `BREAKING CHANGE:` footer.
- Put one logical change in a commit.

Example: `fix(runner): stop the real git when a task is cancelled on Windows`

## Documentation

The README is the short front page. Describe how something works on its page in `docs/` (the list is in
`docs/README.md`), and change the README only when the front page itself is no longer true.
