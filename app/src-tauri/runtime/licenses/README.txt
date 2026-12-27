Third-party programs in the Mandor terminal

Mandor ships two programs of other projects so that its terminals can run.

1. herdr-core (herdr-core.exe)
   Version: 0.1.23
   Mandor uses it to keep the terminals running while Mandor is closed, and to show them again.
   Source: https://github.com/herdrdev/herdr-core
   License: Apache-2.0
   Its license texts: the folder licenses/herdr-core/ (LICENSE, THIRD-PARTY-NOTICES.txt).

2. Microsoft.Windows.Console.ConPTY (conpty.dll, x64/OpenConsole.exe)
   Version: 1.24.260710001, from microsoft/terminal v1.24.11911.0
   Mandor uses it as the pseudo-console that runs each terminal's program.
   Source: https://github.com/microsoft/terminal
   License: MIT
   Its license texts: the folder licenses/conpty/ (LICENSE.txt, NOTICE.md).

Fetched and checked by app/scripts/terminal-runtime.mjs.
