// « La mémoire partagée d'un projet d'équipe » (TS-9, TS-10, `src-tauri/src/teamdocs.rs`): where the team keeps the
// shared memory of a team's project, on the team server (encrypted, with a copy on this machine) or in the repository.
// The spec, the decisions and the documents that went there left with the Docs (ESC-848, docs/DOCS-B5.md): their copy
// was brought once into `.escouade/` of the project.

import { invoke } from './transport';

export interface TeamDocsView {
  canChoose: boolean;
  onServer: boolean;
  journal: string | null;
  online: boolean | null;
  pending: number;
  /** The repository's `.escouade/memory/` files imported, left there for the user to remove (and commit). */
  repoFiles: string[];
}

export const teamDocsApi = {
  status: (id: string) => invoke<TeamDocsView>('team_docs_status', { id }),
  choose: (id: string, server: boolean, journal: string | null = null) => invoke<TeamDocsView>('team_docs_choose', { id, server, journal }),
};
