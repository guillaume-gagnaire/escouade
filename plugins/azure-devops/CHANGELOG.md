# Changelog

## 2.3.0

- A pull request read whole and written on, for Escouade 2.3 (ESC-39): its description, its commits page after page, the files of its last iteration and its threads (lines, sides, replies, state; Azure’s own threads and deleted ones left out); a comment on a line on the last iteration with the file’s `changeTrackingId` (a line read on an older iteration is refused in 422, nothing posted), a thread reopened, and a review posted in order: its text, each remark on its lines, then the vote, saying what already went out if a call fails. It stands on escouade-plugin-kit 0.1.5.

## 2.2.6

- A name put in a route of the API (a branch’s, a repository’s) that is `.` or `..`, or their forms in `%2e`, is refused before anything is sent: the parser of addresses would have resolved it into another route (ESC-648).

## 2.2.5

- A service out of reach (a name the DNS does not know, no connection, a delay passed) has an error of its own, typed as a 503: Escouade asks again later, and the message says to check the connection, the account’s address or the proxy (ESC-536).

## 2.2.4

- Each pull request has its link again, even when Azure DevOps leaves out its repository's `webUrl` (its lists of pull requests do): it is made from the account's address, the project and the repository, on dev.azure.com and on a Server (ESC-437).

## 2.2.3

- Its messages, README and documentation send to the settings pages of Escouade 2.2: Connected services and Advanced › Network (ESC-387).

## 2.2.2

- Its page has its documentation, in French and in English: install, use, permissions, troubleshooting and develop.

## 2.2.1

- Its page says what is true today: a plugin of the store, with its own version, that can be uninstalled.

## 2.2.0

- A WASM module (`run.wasm`), run in Escouade's host: no process of its own any more. It answers as it did. It has its own version, is
  published on the store and can be uninstalled. It may reach the instances its accounts name (`{account}`), as it did as a process.
- Moved to `plugins/azure-devops/` of Escouade's repository (it was `plugins/builtin/dev.escouade.azure-devops/`), with its own LICENSE
  (GPL-3.0-or-later) and this file. Its id does not change.
