# Faux installable

A plugin that only describes a harness, not found until « Installer » runs the command of its manifest (ESC-733): that
command puts a program `fake-inst` (which tells its version, `fake-inst 1.1.0`) in the folder named by `FAKE_INST_BIN`.
`tests/e2e/server-harness-install.spec.ts` installs it on an `escouade-server` from the window.
