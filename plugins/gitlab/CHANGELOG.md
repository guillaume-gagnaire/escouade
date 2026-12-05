# Changelog

## 2.3.0

- A merge request read whole and written on, for Escouade 2.3 (ESC-49): its description, its commits page after page, its files (`diffs`, or the former `changes` of an older instance) and its discussions as threads (lines, sides, ranges, replies, state; GitLab's system notes left out); a comment on a line on the last version with its `base_sha`, `start_sha` and `head_sha` (a line read on an older version is refused in 422, nothing posted), a discussion reopened, and a review posted in order: its text as a note, each remark in a discussion on its lines, then the approval, saying what already went out if a call fails. It stands on escouade-plugin-kit 0.1.5.

## 2.2.5

- A name put in a route of the API (a branch’s, a repository’s) that is `.` or `..`, or their forms in `%2e`, is refused before anything is sent: the parser of addresses would have resolved it into another route (ESC-648).

## 2.2.4

- A service out of reach (a name the DNS does not know, no connection, a delay passed) has an error of its own, typed as a 503: Escouade asks again later, and the message says to check the connection, the account’s address or the proxy (ESC-536).

## 2.2.3

- Its messages, README and documentation send to the settings pages of Escouade 2.2: Connected services and Advanced › Network (ESC-387).

## 2.2.2

- Its page has its documentation, in French and in English: install, use, permissions, troubleshooting and develop.

## 2.2.1

- A next page outside the API is not followed: the token stays on it.

## 2.2.0

- A WASM module (`run.wasm`), run in Escouade's host: no process of its own any more. It answers as it did. It has its own version, is
  published on the store and can be uninstalled. It may reach the instances its accounts name (`{account}`), as it did as a process.
- Moved to `plugins/gitlab/` of Escouade's repository (it was `plugins/builtin/dev.escouade.gitlab/`), with its own LICENSE
  (GPL-3.0-or-later) and this file. Its id does not change.
