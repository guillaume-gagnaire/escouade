# Troubleshooting

The messages below are those Escouade and the plugin show; `{…}` is what changes from one time to the next.

## The agent does not start

**“Grok Build not found. Install it or give its path in the settings.”**
Escouade did not find `grok`. Install Grok Build (see the Install tab), or give the path of its executable in Settings › Accounts and harnesses.

**“Connect this account: Grok Build doesn’t open the agent’s session without a sign-in, and it refused the sign-in: {reason}. …”**
Grok asks for a sign-in (`authenticate`) and Escouade’s does not fit: the account’s folder is not signed in (“Not signed in”), or the key is refused. Sign the folder in (`GROK_HOME=<folder> grok login`), or give the account’s key again, then send a message.

**“Grok Build speaks ACP {version}, Escouade ACP 1: update Grok Build.”**
Grok speaks another version of ACP. `grok update`.

**“The plugin Grok Build (dev.escouade.grok) is off or not loaded”**, **“… is no longer installed”**
Turn it back on or install it again from the Plugins view; the agents’ conversations are kept.

**A Grok agent in a private project does not start**
On Windows, Grok has no sandbox to hold the fence: choose another harness for that project. On macOS and Linux, the conversation says why: an account with no folder of its own (connect it in Settings › Accounts and harnesses), or the sandbox Grok refuses (on Linux, `bubblewrap` must be installed to refuse a read).

## During a turn

**“The Grok Build session couldn’t be resumed: new session (context cleared)”**
Grok did not find the agent’s session. The agent goes on with a new session; Escouade gives it its instructions again and a summary of what was done.

**“Grok Build: {error}”**
Grok ended the turn in error, or refused a setting (the mode, the model, the effort), in its own words. Read them; if it comes back, report it with Grok Build’s version (`grok --version`).

## Written texts

**“Grok Build gave no answer”**, or the first line of its error (“not signed in”…)
`grok -p` gave no answer. Most often the account is not signed in: see above.

**“Grok Build gave an empty answer ({reason})”**
Grok ended with no text (a refusal, a limit). Try again, or choose another harness in Settings › Agents › Written texts.

## The plugin

**“The Grok Build plugin restarted.”**
Escouade launched it again. The agent keeps its session, its turn and the requests that wait.

**“The Grok Build plugin stopped after {n} crashes”**
After three crashes in five minutes, Escouade no longer restarts it. Restart it in Settings › Plugins, then send a message. Its log says what happened.
