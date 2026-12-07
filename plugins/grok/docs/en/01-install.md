# Install

Three steps: Grok Build on your machine, the plugin in Escouade, then an account.

## 1. Install Grok Build

Install it with its script:

- Windows (PowerShell): `irm https://x.ai/cli/install.ps1 | iex`
- macOS and Linux: `curl -fsSL https://x.ai/cli/install.sh | bash`

Escouade finds it in the `PATH` under the name `grok`. Settings › Accounts and harnesses shows the executable found and its version. `grok update` updates it: Escouade always launches it with `--no-auto-update` and `GROK_DISABLE_AUTOUPDATER=1`, so that it does not change version in the middle of a turn.

## 2. Install the plugin

1. Open the Plugins view: the puzzle-piece icon of the projects bar, or Settings › Plugins.
2. If it is not already in **Installed**, open **Store** and look for “Grok Build”.
3. On its page, click **Install**. The installation window says what it will be able to do: “Runs in Escouade, isolated” and “Launches this program of your computer for its agents, with your rights”, with `grok agent stdio --no-auto-update`. Confirm.

Once installed, an account, an agent or a project that chooses Grok Build keeps it at each start. Like any plugin, it is turned off by its switch in the Plugins view and uninstalled from its page. Off or uninstalled, no Grok agent starts; their conversations stay.

## 3. Connect an account

No account exists at first: an agent starts only on an account you added.

1. Open Settings › Accounts and harnesses, then click **Add an account…** and choose the harness “Grok Build”.
2. Choose:
   - **The machine’s account**: `~/.grok` (or the `GROK_HOME` of your environment), as `grok` already has it.
   - **A new account**, with a folder of its own (`GROK_HOME`), where `grok` keeps its sign-in, its sessions and its configuration. Its **Sign-in** is your choice:
     - **xAI account**: “Create and sign in” opens a terminal in the window, where `grok login` runs in the account’s folder and opens your browser. On an Escouade server it is `grok login --device-auth`: a code to type on another device. Escouade never sees your credentials.
     - **API key**: an xAI key (`xai-…`, from console.x.ai, API Keys), pasted in the form.
3. In the account’s card, set the model, the effort and the mode of new agents. **Sign in again…** runs `grok login` in its folder again; **Change the key…** gives an account by key its key again.

At launch, Escouade tells `grok` how to sign in (`authenticate`): by the key for an account by key, by the sign-in kept in its folder otherwise. If neither fits, the agent says “Connect this account”.

## What Escouade keeps of an account

- **The list of accounts** (name, order, settings) is in Escouade’s settings, `~/.escouade/settings.json`.
- **The API key** of an account is kept in the system’s keychain, and given to its agents by `XAI_API_KEY`: never in a file nor on a command line. The plugin never sees it; it only knows that the account goes by a key.
- **The sign-in of a folder** stays `grok`’s (`auth.json` of its `GROK_HOME`). Escouade does not read it.

The account’s card has a gauge of the month: the share of its plan’s limit already used and its reset, read by `grok usage --json` in the account’s folder (Grok’s background service gives it; on its first start, it may take a while). An account signed in nowhere is not read.
