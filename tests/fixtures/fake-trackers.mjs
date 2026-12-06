#!/usr/bin/env node
// Test double of Jira Cloud, Trello, GitHub Issues, ClickUp, a self-hosted GitLab and Azure DevOps on one local HTTP server, for the end-to-end
// tests and to try the integrations without real accounts:
//   node tests/fixtures/fake-trackers.mjs --port 4101
// then, in Escouade: Jira's site = http://127.0.0.1:4101 (any e-mail, any token but "bad"), and the
// app started with ESCOUADE_TRELLO_API=http://127.0.0.1:4101/1 and
// ESCOUADE_GITHUB_API=http://127.0.0.1:4101/github, ESCOUADE_CLICKUP_API=http://127.0.0.1:4101/clickup/api/v2
// (any key or token but "bad"); GitLab: connect a code host of kind GitLab at http://127.0.0.1:4101 (its API at
// the root, /api/v4), its projects then GitLab Issues' sources; Azure DevOps: the app started with
// ESCOUADE_AZURE_DEVOPS_API=http://127.0.0.1:4101/azure, then a code host of kind Azure DevOps at dev.azure.com/acme.
// Bitbucket Cloud: the app started with ESCOUADE_BITBUCKET_API=http://127.0.0.1:4101/bitbucket/2.0, then a code host of kind
// Bitbucket at bitbucket.org (any e-mail, any token but "bad").
// What the app changed is kept in memory: GET /__writes lists the writes received.

import http from 'node:http';
import { pathToFileURL } from 'node:url';

function seed() {
  const adf = (...blocks) => ({ type: 'doc', version: 1, content: blocks });
  const para = (text) => ({ type: 'paragraph', content: [{ type: 'text', text }] });
  const bullets = (...items) => ({
    type: 'bulletList',
    content: items.map((t) => ({ type: 'listItem', content: [para(t)] })),
  });
  return {
    jira: {
      statuses: [
        { id: '1', name: 'To Do' },
        { id: '3', name: 'In Progress' },
        { id: '10', name: 'In Review' },
        { id: '5', name: 'Done' },
      ],
      issues: [
        {
          key: 'ATL-1287',
          summary: 'Rafraîchir le token silencieusement côté client',
          type: 'Story',
          priority: 'High',
          assignee: 'Ada Lovelace',
          status: '1',
          labels: ['claude-ready'],
          description: adf(
            para('Le token expire pendant la saisie : le client doit le renouveler avant.'),
            para('Acceptance criteria:'),
            bullets('Refresh avant expiration', 'Aucune erreur 401 visible'),
          ),
        },
        {
          key: 'ATL-1290',
          summary: "Erreur 500 quand l'email contient un « + »",
          type: 'Bug',
          priority: 'Highest',
          assignee: null,
          status: '1',
          labels: [],
          description: adf(para('Reproduit avec ada+test@atlas.dev.')),
        },
      ],
    },
    trello: {
      lists: [
        { id: 'l1', name: 'Prêt pour Claude' },
        { id: 'l2', name: 'En cours' },
        { id: 'l3', name: 'À tester' },
        { id: 'l4', name: 'Terminé' },
      ],
      cards: [
        {
          id: 'c151',
          idShort: 151,
          name: "Exporter le journal d'audit en CSV",
          desc: 'Les administrateurs exportent le journal.',
          idList: 'l1',
          labels: [{ name: 'claude-ready' }],
          idMembers: ['m1'],
          checklists: [{ name: "Critères d'acceptation", items: ['Filtre par date', 'Colonnes horodatage, IP, résultat'] }],
        },
        {
          id: 'c156',
          idShort: 156,
          name: 'Email de bienvenue',
          desc: '## Critères\n- Template HTML\n- Envoi à la création du compte',
          idList: 'l1',
          labels: [],
          idMembers: [],
          checklists: [],
        },
      ],
    },
    github: {
      labels: ['in-progress', 'à tester', 'claude-ready', 'bug'],
      issues: [
        {
          number: 42,
          title: 'Mode sombre du site',
          body: '- [ ] Bascule persistée\n- [ ] Contrastes AA',
          state: 'open',
          labels: ['claude-ready'],
          assignee: 'ada',
        },
        {
          number: 43,
          title: 'Lien cassé dans le footer',
          body: 'Le lien « Contact » mène à une 404.',
          state: 'open',
          labels: ['bug'],
          assignee: null,
        },
      ],
      // The pull requests opened by the app (ESC-64), from #101: open, their CI running, until POST
      // /__github/pulls/<n> sets what a test wants of them ({ checks: 'FAILURE', changesRequested: true, … }), the
      // repository it is in (`repo`, acme/demo by default) and the one of its branch (`headRepo`: a fork's, ESC-238);
      // `thirdParty`: a failed status of another CI (ci/jenkins), which keeps no log (ESC-60).
      pulls: [],
      // Who may be asked for a review on acme/demo and its labels (ESC-488, `PrCandidates`).
      assignable: ['ada', 'marta', 'bob'],
      prLabels: [
        { name: 'bug', color: 'd73a4a', description: 'Quelque chose ne marche pas' },
        { name: 'auth', color: '0e8a16', description: '' },
        { name: '<img src=x onerror=alert(1)>', color: 'ffffff', description: '' },
      ],
      // The settings of acme/demo (ESC-62): its merge methods and « Allow auto-merge », set by POST /__github/repo.
      repo: { allow_merge_commit: true, allow_squash_merge: true, allow_rebase_merge: true, allow_auto_merge: false },
      // The forks and the repository each was forked from (`repository.parent`).
      forks: { 'ada/demo': 'acme/demo', 'bob/demo': 'acme/demo' },
      // The deployments of the repository's environments (ESC-67), newest first, set by POST /__github/deployments:
      // { environment, sha, state, url, log }; their ids from 1001.
      deployments: [],
      // The CI of the branches without a pull request (ESC-63), by name: none until POST /__github/branches/<name>
      // sets it ({ checks: 'FAILURE' | 'SUCCESS' | 'PENDING', thirdParty }); its job `test` (91) keeps a coloured log.
      branches: {},
    },
    // Gitea (ESC-51): an instance at the server's root (`/api/v1`, Gitea 1.27), silent until a test sets its pull
    // request on acme/demo by POST /__gitea/pulls/<n> ({ title, body, head, sha, baseSha, labels, commits, files,
    // reviews: [{ id, user, state, body, comments: [{ id, path, position, original_position, body, user, resolved }] }],
    // talk: [{ id, user, body }] }); the reviews the app posts, its threads resolved and opened again, are kept there.
    gitea: { pulls: [] },
    // Azure DevOps (ESC-241): the pull requests opened by the app on acme/demo/demo, from #101, until POST
    // /__azure/pulls/<n> sets what a test wants of them ({ checks: 'FAILURE', changesRequested: true, … }).
    // Azure Boards (ESC-242): the work items of the project demo (process Agile), their states changed by PATCH.
    azure: {
      pulls: [],
      items: [
        {
          id: 101,
          type: 'User Story',
          title: 'Factures en PDF',
          state: 'New',
          tags: 'facturation',
          assigned: 'Ada Lovelace',
          description: '<div>Exporter les factures du mois.</div>',
          acceptance: '<ul><li>50 factures par page</li><li>Un PDF par facture</li></ul>',
        },
        {
          id: 102,
          type: 'Bug',
          title: 'Le panier se vide',
          state: 'Active',
          tags: '',
          assigned: null,
          reproSteps: '<p>Ajouter un article, recharger la page.</p>',
        },
        { id: 103, type: 'Task', title: 'Ancienne tâche', state: 'Closed', tags: '', assigned: 'Ada Lovelace' },
      ],
    },
    // Bitbucket Cloud (ESC-50): the pull requests of acme/demo a test sets by POST /__bitbucket/pulls/<n>.
    bitbucket: { pulls: [] },
    // ClickUp: the workspace Atlas, its space Produit, the list « Sprint 12 » in the folder Sprints
    // (its own statuses) and the list « Backlog » outside any folder.
    clickup: {
      statuses: [
        { id: 'sc_open', status: 'to do', type: 'open', orderindex: 0 },
        { id: 'sc_doing', status: 'in progress', type: 'custom', orderindex: 1 },
        { id: 'sc_review', status: 'review', type: 'custom', orderindex: 2 },
        { id: 'sc_closed', status: 'complete', type: 'closed', orderindex: 3 },
      ],
      tasks: [
        {
          id: '86abx3',
          custom_id: 'ABC-12',
          name: "Exporter le journal d'audit en CSV",
          markdown_description: 'Les administrateurs exportent le journal.',
          status: 'to do',
          tags: ['claude-ready'],
          assignees: [183],
          checklists: [{ name: "Critères d'acceptation", items: ['Filtre par date', 'Colonnes horodatage, IP, résultat'] }],
        },
        {
          id: '86abx4',
          custom_id: 'ABC-13',
          name: 'Page de connexion plus rapide',
          markdown_description: '## Critères\n- Moins de 1 s sur 4G',
          status: 'in progress',
          tags: [],
          assignees: [],
          checklists: [],
        },
        {
          id: '86abx5',
          custom_id: 'ABC-9',
          name: 'Ancienne tâche finie',
          markdown_description: '',
          status: 'complete',
          tags: [],
          assignees: [183],
          checklists: [],
        },
      ],
    },
    // GitLab: the project acme/api of the instance, its labels, a board's lists, and its issues.
    gitlab: {
      projects: ['acme/api', 'acme/web/app'],
      labels: ['bug', 'claude-ready', 'Doing', 'To review'],
      lists: ['Doing', 'To review'],
      issues: [
        {
          iid: 7,
          title: 'Paginer la liste des factures',
          description:
            'La liste charge tout d’un coup.\n\n## Critères d’acceptation\n- [ ] 50 factures par page\n- [ ] Un lien vers la page suivante',
          state: 'opened',
          labels: ['claude-ready'],
          author: 'grace',
          assignee: null,
        },
        {
          iid: 8,
          title: 'Exporter les factures en PDF',
          description: '',
          state: 'opened',
          labels: ['bug'],
          author: 'ada',
          assignee: 'ada',
        },
        { iid: 3, title: 'Ancienne issue fermée', description: '', state: 'closed', labels: [], author: 'ada', assignee: null },
      ],
      notes: [],
      // Its merge requests, set by POST /__gitlab/mrs/<iid> (ESC-49): what a test wants of one, read whole.
      mrs: {},
    },
    writes: [],
  };
}

const JIRA_TYPES = { Story: '10001', Bug: '10004' };

/** `adjust` changes the data it starts from (the website's screenshots give their own issues). */
export function startFakeTrackers(port = 0, adjust = (db) => db) {
  let db = adjust(seed());
  const server = http.createServer((req, res) => {
    let body = '';
    req.on('data', (d) => (body += d));
    req.on('end', () => {
      const url = new URL(req.url, 'http://x');
      const send = (status, value) => {
        const text = value === undefined ? '' : JSON.stringify(value);
        res.writeHead(status, { 'Content-Type': 'application/json' });
        res.end(text);
      };
      // A text as it is (a job's log).
      send.text = (status, text) => {
        res.writeHead(status, { 'Content-Type': 'text/plain' });
        res.end(text);
      };
      // With headers of its own (GitLab's pages).
      send.with = (status, value, headers) => {
        res.writeHead(status, { 'Content-Type': 'application/json', ...headers });
        res.end(JSON.stringify(value));
      };
      const json = () => {
        try {
          return JSON.parse(body || 'null');
        } catch {
          return null;
        }
      };
      // Jira's search is a POST that changes nothing.
      if (req.method !== 'GET' && !url.pathname.startsWith('/__') && url.pathname !== '/rest/api/3/search/jql') {
        db.writes.push({ method: req.method, path: url.pathname, query: Object.fromEntries(url.searchParams), body: json() });
      }
      try {
        route(req.method, url, json, send, req.headers);
      } catch (e) {
        send(500, { message: String(e) });
      }
    });
  });

  /** The token "bad", however it is sent, is refused. */
  const bad = (headers, url) => {
    const auth = headers.authorization ?? '';
    const basic = auth.startsWith('Basic ') ? Buffer.from(auth.slice(6), 'base64').toString().split(':').pop() : null;
    return (
      basic === 'bad' ||
      auth === 'Bearer bad' ||
      auth === 'bad' ||
      headers['private-token'] === 'bad' ||
      url.searchParams.get('token') === 'bad'
    );
  };

  function route(method, url, json, send, headers) {
    const p = url.pathname;
    if (p === '/__writes') return send(200, db.writes);
    if (p === '/__reset') {
      db = seed();
      return send(200, {});
    }
    if (bad(headers, url))
      return send(
        401,
        p.startsWith('/1/')
          ? 'invalid token'
          : p.startsWith('/clickup/')
            ? { err: 'Token invalid', ECODE: 'OAUTH_025' }
            : { message: 'Bad credentials', errorMessages: [] },
      );

    // A merge request of acme/api, whole (ESC-49): { title, description, head, sha, base, labels, commits: [{ sha,
    // message, author, date }], diffs: [GitLab's diff], discussions: [GitLab's discussion] }.
    let mrSet = p.match(/^\/__gitlab\/mrs\/(\d+)$/);
    if (mrSet && method === 'POST') {
      const b = json() ?? {};
      db.gitlab.mrs[mrSet[1]] = { iid: Number(mrSet[1]), labels: [], commits: [], diffs: [], discussions: [], approvedBy: [], ...b };
      return send(200, {});
    }

    // ---------- GitLab (a self-hosted instance: its API at the root) ----------
    if (p === '/api/v4/version') return send(headers['private-token'] ? 200 : 401, { message: '401 Unauthorized' });
    if (p === '/api/v4/user') return send(200, { username: 'ada' });
    // A token that may only read: the API right is missing.
    if (p === '/api/v4/personal_access_tokens/self') return send(200, { scopes: ['read_api', 'read_user'] });
    // GitLab Issues: its projects (their path encoded as one segment), labels, boards and issues.
    const gl = db.gitlab;
    const glIssue = (i, path) => ({
      iid: i.iid,
      title: i.title,
      description: i.description,
      state: i.state,
      labels: i.labels,
      author: { username: i.author },
      assignees: i.assignee ? [{ username: i.assignee }] : [],
      issue_type: 'issue',
      web_url: `https://gitlab.acme.dev/${path}/-/issues/${i.iid}`,
    });
    if (p === '/api/v4/projects')
      return send(
        200,
        gl.projects.map((path, i) => ({ id: i + 1, path_with_namespace: path })),
      );
    let g4 = p.match(/^\/api\/v4\/projects\/([^/]+)(\/.*)?$/);
    if (g4) {
      const path = decodeURIComponent(g4[1]);
      const r = g4[2] ?? '';
      if (!gl.projects.includes(path)) return send(404, { message: '404 Project Not Found' });
      if (r === '/labels')
        return send(
          200,
          gl.labels.map((name, id) => ({ id, name })),
        );
      if (r === '/boards')
        return send(200, [
          { id: 1, name: 'Development', lists: gl.lists.map((name, position) => ({ id: position, position, label: { name } })) },
        ]);
      if (r === '/issues') {
        const q = (k) => url.searchParams.get(k);
        const text = (q('search') ?? '').toLowerCase();
        const all = gl.issues
          .filter((i) => !q('state') || i.state === q('state'))
          .filter((i) => !q('assignee_username') || i.assignee === q('assignee_username'))
          .filter(
            (i) =>
              !q('labels') ||
              q('labels')
                .split(',')
                .every((l) => i.labels.includes(l)),
          )
          .filter((i) => !text || `${i.title} ${i.description}`.toLowerCase().includes(text));
        const per = Number(q('per_page') ?? 20);
        const page = Number(q('page') ?? 1);
        const items = all.slice((page - 1) * per, page * per);
        const next = page * per < all.length ? String(page + 1) : '';
        return send.with(
          200,
          items.map((i) => glIssue(i, path)),
          { 'X-Total': String(all.length), 'X-Next-Page': next, 'X-Page': String(page) },
        );
      }
      if (r === '') return send(200, { id: 1, path_with_namespace: path, squash_option: 'default_off', forked_from_project: null });
      if (r === '/deployments' || r === '/pipelines') return send(200, []);
      const at = '2026-12-01T10:00:00.000Z';
      const glMr = (m) => ({
        id: 1000 + m.iid,
        iid: m.iid,
        project_id: 1,
        title: m.title,
        description: m.description ?? '',
        state: 'opened',
        created_at: at,
        updated_at: at,
        target_branch: 'main',
        source_branch: m.head,
        source_project_id: 1,
        target_project_id: 1,
        author: { username: 'bob' },
        reviewers: [],
        labels: m.labels,
        draft: false,
        detailed_merge_status: 'mergeable',
        has_conflicts: false,
        merge_when_pipeline_succeeds: false,
        blocking_discussions_resolved: !m.discussions.some((d) => d.notes.some((n) => n.resolvable && !n.resolved)),
        sha: m.sha,
        head_pipeline: null,
        changes_count: String(m.diffs.length),
        diff_refs: { base_sha: m.base, head_sha: m.sha, start_sha: m.base },
        web_url: `https://gitlab.acme.dev/${path}/-/merge_requests/${m.iid}`,
      });
      if (r === '/merge_requests' && method === 'GET') {
        const branch = url.searchParams.get('source_branch');
        return send(
          200,
          Object.values(gl.mrs)
            .filter((m) => !branch || m.head === branch)
            .map(glMr),
        );
      }
      const mrOf = r.match(/^\/merge_requests\/(\d+)(\/.*)?$/);
      if (mrOf) {
        const m = gl.mrs[mrOf[1]];
        if (!m) return send(404, { message: '404 Not found' });
        const sub = mrOf[2] ?? '';
        const version = {
          id: 1,
          head_commit_sha: m.sha,
          base_commit_sha: m.base,
          start_commit_sha: m.base,
          created_at: at,
          merge_request_id: 1000 + m.iid,
          state: 'collected',
          real_size: String(m.diffs.length),
        };
        const discussion = (id) => m.discussions.find((d) => d.id === id);
        const note = (id, body, extra = {}) => ({
          id,
          type: null,
          body,
          author: { username: 'ada' },
          created_at: at,
          updated_at: at,
          system: false,
          resolvable: false,
          ...extra,
        });
        if (sub === '') return send(200, glMr(m));
        if (sub === '/approvals') return send(200, { approved_by: m.approvedBy.map((u) => ({ user: { username: u } })) });
        if (sub === '/reviewers') return send(200, []);
        if (sub === '/commits')
          return send(
            200,
            [...m.commits].reverse().map((c) => ({
              id: c.sha,
              short_id: c.sha.slice(0, 8),
              title: c.message.split('\n')[0],
              message: c.message,
              author_name: c.author,
              authored_date: c.date,
              committed_date: c.date,
              created_at: c.date,
              web_url: `https://gitlab.acme.dev/${path}/-/commit/${c.sha}`,
            })),
          );
        if (sub === '/diffs') return send(200, m.diffs);
        if (sub === '/versions') return send(200, [version]);
        if (sub === '/versions/1') return send(200, { ...version, commits: [], diffs: m.diffs });
        if (sub === '/discussions' && method === 'GET') return send(200, m.discussions);
        if (sub === '/discussions' && method === 'POST') {
          const b = json() ?? {};
          const d = {
            id: `d${m.discussions.length + 1}`.padEnd(40, '0'),
            individual_note: false,
            notes: [
              note(9000 + m.discussions.length, b.body, { type: 'DiffNote', resolvable: true, resolved: false, position: b.position }),
            ],
          };
          m.discussions.push(d);
          return send(201, d);
        }
        if (sub === '/notes' && method === 'POST') {
          const b = json() ?? {};
          const d = {
            id: `n${m.discussions.length + 1}`.padEnd(40, '0'),
            individual_note: true,
            notes: [note(8000 + m.discussions.length, b.body)],
          };
          m.discussions.push(d);
          return send(201, d.notes[0]);
        }
        if (sub === '/approve' && method === 'POST') {
          m.approvedBy.push('ada');
          return send(201, { approved: true });
        }
        let one = sub.match(/^\/discussions\/([^/]+)(\/notes)?$/);
        if (one) {
          const d = discussion(decodeURIComponent(one[1]));
          if (!d) return send(404, { message: '404 Discussion Not Found' });
          if (one[2] && method === 'POST') {
            const n = note(7000 + d.notes.length, json()?.body);
            d.notes.push(n);
            return send(201, n);
          }
          if (method === 'PUT') {
            const resolved = json()?.resolved === true;
            for (const n of d.notes) if (n.resolvable) n.resolved = resolved;
            return send(200, d);
          }
          return send(200, d);
        }
        return send(404, { message: `404 Not Found: ${method} ${p}` });
      }
      g4 = r.match(/^\/issues\/(\d+)(\/notes)?$/);
      if (g4) {
        const issue = gl.issues.find((i) => i.iid === Number(g4[1]));
        if (!issue) return send(404, { message: '404 Issue Not Found' });
        if (g4[2]) {
          gl.notes.push({ iid: issue.iid, body: json()?.body });
          return send(201, { id: gl.notes.length, body: json()?.body });
        }
        if (method === 'PUT') {
          const b = json() ?? {};
          if (b.state_event === 'close') issue.state = 'closed';
          if (b.state_event === 'reopen') issue.state = 'opened';
          const off = (b.remove_labels ?? '').split(',').filter(Boolean);
          issue.labels = issue.labels.filter((l) => !off.includes(l));
          for (const l of (b.add_labels ?? '').split(',').filter(Boolean)) if (!issue.labels.includes(l)) issue.labels.push(l);
        }
        return send(200, glIssue(issue, path));
      }
      return send(404, { message: `404 Not Found: ${method} ${p}` });
    }

    // ---------- Jira ----------
    const j = db.jira;
    const status = (id) => j.statuses.find((s) => s.id === id);
    const issueOf = (key) => j.issues.find((i) => i.key === key);
    if (p === '/rest/api/3/myself') return send(200, { accountId: 'acc-ada', emailAddress: 'ada@atlas.dev', displayName: 'Ada Lovelace' });
    if (p === '/rest/api/3/project/search')
      return send(200, {
        isLast: true,
        values: [
          { key: 'ATL', name: 'Atlas' },
          { key: 'MOB', name: 'Mobile' },
        ],
      });
    let m = p.match(/^\/rest\/api\/3\/project\/([^/]+)\/statuses$/);
    if (m) return send(200, [{ name: 'Story', statuses: j.statuses }]);
    if (p === '/rest/api/3/search/jql' && method === 'POST') {
      const jql = json()?.jql ?? '';
      const label = jql.match(/labels = "([^"]+)"/)?.[1];
      const key = jql.match(/key = "([^"]+)"/)?.[1];
      const text = jql.match(/text ~ "([^"]+)"/)?.[1]?.toLowerCase();
      const issues = j.issues
        .filter((i) => i.key.startsWith('ATL-') && jql.includes('project = "ATL"'))
        .filter((i) => status(i.status).name !== 'Done')
        .filter((i) => !jql.includes('assignee = currentUser()') || i.assignee === 'Ada Lovelace')
        .filter((i) => !label || i.labels.includes(label))
        .filter((i) => !key || i.key === key)
        .filter((i) => !text || i.summary.toLowerCase().includes(text))
        .map((i) => ({
          id: i.key,
          key: i.key,
          fields: {
            summary: i.summary,
            issuetype: { id: JIRA_TYPES[i.type], name: i.type },
            priority: { name: i.priority },
            assignee: i.assignee ? { displayName: i.assignee } : null,
            status: status(i.status),
            labels: i.labels,
            description: i.description,
          },
        }));
      return send(200, { issues });
    }
    m = p.match(/^\/rest\/api\/3\/issue\/([^/]+)(\/transitions|\/comment)?$/);
    if (m) {
      const issue = issueOf(decodeURIComponent(m[1]));
      if (!issue) return send(404, { errorMessages: ["Le ticket n'existe pas."] });
      if (!m[2]) return send(200, { key: issue.key, fields: { status: status(issue.status) } });
      if (m[2] === '/comment') return send(201, { id: String(db.writes.length) });
      if (method === 'GET') return send(200, { transitions: j.statuses.map((s) => ({ id: `t${s.id}`, name: s.name, to: s })) });
      const to = json()?.transition?.id?.replace(/^t/, '');
      if (!status(to)) return send(400, { errorMessages: ['Transition inconnue.'] });
      issue.status = to;
      return send(204);
    }

    // ---------- Trello ----------
    const t = db.trello;
    if (p === '/1/members/me') return send(200, { id: 'm1', username: 'ada', fullName: 'Ada Lovelace' });
    if (p === '/1/members/me/boards') return send(200, [{ id: 'b1', name: 'Atlas — Backlog produit' }]);
    if (p === '/1/boards/b1/lists') return send(200, t.lists);
    if (p === '/1/boards/b1/cards/open')
      return send(
        200,
        t.cards.map(({ checklists, ...c }) => ({ ...c, shortUrl: `https://trello.com/c/${c.id}` })),
      );
    if (p === '/1/boards/b1/checklists')
      return send(
        200,
        t.cards.flatMap((c) =>
          c.checklists.map((l, i) => ({ id: `${c.id}-${i}`, idCard: c.id, name: l.name, checkItems: l.items.map((name) => ({ name })) })),
        ),
      );
    m = p.match(/^\/1\/cards\/([^/]+)(\/actions\/comments)?$/);
    if (m) {
      const card = t.cards.find((c) => c.id === m[1]);
      if (!card) return send(404, 'model not found');
      if (m[2]) return send(200, { id: String(db.writes.length) });
      const list = url.searchParams.get('idList');
      if (list) card.idList = list;
      return send(200, { id: card.id, idList: card.idList });
    }

    // ---------- ClickUp (API v2) ----------
    const cu = db.clickup;
    const cuStatus = (name) => cu.statuses.find((s) => s.status === name);
    const cuTask = (t) => ({
      id: t.id,
      custom_id: t.custom_id,
      name: t.name,
      markdown_description: t.markdown_description,
      status: { status: t.status, type: cuStatus(t.status)?.type ?? 'open' },
      priority: null,
      assignees: t.assignees.map((id) => ({ id, username: 'Ada Lovelace' })),
      tags: t.tags.map((name) => ({ name })),
      checklists: t.checklists.map((c, i) => ({
        id: `${t.id}-${i}`,
        name: c.name,
        items: c.items.map((name, orderindex) => ({ id: `${t.id}-${i}-${orderindex}`, name, orderindex, resolved: false })),
      })),
      url: `https://app.clickup.com/t/${t.id}`,
      list: { id: 'l1' },
    });
    if (p.startsWith('/clickup/api/v2/')) {
      const r = p.slice('/clickup/api/v2'.length);
      if (r === '/user') return send(200, { user: { id: 183, username: 'Ada Lovelace', email: 'ada@atlas.dev' } });
      if (r === '/team') return send(200, { teams: [{ id: '9001', name: 'Atlas' }] });
      if (r === '/team/9001/space') return send(200, { spaces: [{ id: '790', name: 'Produit' }] });
      if (r === '/space/790/folder')
        return send(200, { folders: [{ id: '457', name: 'Sprints', lists: [{ id: 'l1', name: 'Sprint 12' }] }] });
      if (r === '/space/790/list') return send(200, { lists: [{ id: 'l0', name: 'Backlog' }] });
      if (r === '/list/l1') return send(200, { id: 'l1', name: 'Sprint 12', statuses: cu.statuses });
      if (r === '/list/l1/task') {
        const all = (k) => url.searchParams.getAll(k);
        const tasks = cu.tasks
          .filter((t) => !['closed', 'done'].includes(cuStatus(t.status)?.type))
          .filter((t) => !all('assignees[]').length || t.assignees.some((a) => all('assignees[]').includes(String(a))))
          .filter((t) => !all('statuses[]').length || all('statuses[]').includes(t.status))
          .filter((t) => !all('tags[]').length || t.tags.some((g) => all('tags[]').includes(g)))
          .map(cuTask);
        return send(200, { tasks, last_page: true });
      }
      m = r.match(/^\/list\/([^/]+)/);
      if (m) return send(404, { err: 'List not found', ECODE: 'ITEM_013' });
      m = r.match(/^\/task\/([^/]+)(\/comment)?$/);
      if (m) {
        const id = decodeURIComponent(m[1]);
        const task = cu.tasks.find((t) => (url.searchParams.get('custom_task_ids') === 'true' ? t.custom_id === id : t.id === id));
        if (!task) return send(404, { err: 'Task not found', ECODE: 'ITEM_013' });
        if (m[2]) return send(200, { id: db.writes.length, hist_id: String(db.writes.length), date: Date.now() });
        if (method === 'PUT') {
          const to = json()?.status;
          if (!cuStatus(to)) return send(400, { err: 'Status does not exist', ECODE: 'ITEM_062' });
          task.status = to;
        }
        return send(200, cuTask(task));
      }
      return send(404, { err: `Route not found: ${method} ${r}`, ECODE: 'APP_001' });
    }

    // ---------- Gitea (ESC-51): acme/demo on an instance at the root, once a test set its pull request ----------
    const gt = db.gitea;
    m = p.match(/^\/__gitea\/pulls\/(\d+)$/);
    if (m) {
      const set = json() ?? {};
      let pull = gt.pulls.find((x) => x.number === Number(m[1]));
      if (!pull) {
        pull = { number: Number(m[1]), state: 'open', base: 'main', labels: [], commits: [], files: [], reviews: [], talk: [] };
        gt.pulls.push(pull);
      }
      Object.assign(pull, set);
      return send(200, pull);
    }
    if (gt.pulls.length && p.startsWith('/api/v1/')) {
      const g = p.slice('/api/v1'.length);
      const web = `http://${headers.host}`;
      const user = (login) => ({ id: login.length, login, full_name: login, email: `${login}@example.org` });
      const at = '2026-12-01T10:00:00Z';
      const giteaPull = (x) => ({
        id: 1000 + x.number,
        number: x.number,
        url: `${web}/acme/demo/pulls/${x.number}`,
        html_url: `${web}/acme/demo/pulls/${x.number}`,
        user: user(x.author ?? 'bob'),
        title: x.title,
        body: x.body ?? '',
        labels: x.labels.map((name, i) => ({ id: i + 1, name, color: '00aabb' })),
        state: x.state,
        draft: false,
        mergeable: true,
        merged: false,
        merged_at: null,
        requested_reviewers: [],
        head: { label: x.head, ref: x.head, sha: x.sha, repo_id: 5, repo: { id: 5, full_name: 'acme/demo' } },
        base: { label: x.base, ref: x.base, sha: x.baseSha ?? 'b'.repeat(40), repo_id: 5, repo: { id: 5, full_name: 'acme/demo' } },
        merge_base: x.baseSha ?? 'b'.repeat(40),
        additions: x.files.reduce((n, f) => n + (f.additions ?? 0), 0),
        deletions: x.files.reduce((n, f) => n + (f.deletions ?? 0), 0),
        changed_files: x.files.length,
        created_at: at,
        updated_at: at,
      });
      const review = (r) => ({
        id: r.id,
        user: user(r.user),
        state: r.state,
        body: r.body ?? '',
        commit_id: r.commit ?? '',
        stale: false,
        official: true,
        dismissed: false,
        comments_count: r.comments.length,
        submitted_at: r.at ?? at,
        updated_at: r.at ?? at,
      });
      const comment = (r, c) => ({
        id: c.id,
        body: c.body,
        user: user(c.user ?? r.user),
        resolver: c.resolved ? user('ada') : null,
        pull_request_review_id: r.id,
        path: c.path,
        commit_id: r.commit ?? '',
        original_commit_id: r.commit ?? '',
        diff_hunk: '@@ -1,3 +1,3 @@',
        position: c.position ?? 0,
        original_position: c.original_position ?? 0,
        created_at: c.at ?? r.at ?? at,
        updated_at: c.at ?? r.at ?? at,
      });
      // Gitea's pages: `X-HasMore` says whether one follows.
      const page = (all) => {
        const limit = Number(url.searchParams.get('limit') ?? 50);
        const n = Number(url.searchParams.get('page') ?? 1);
        return send.with(200, all.slice((n - 1) * limit, n * limit), {
          'X-HasMore': String(n * limit < all.length),
          'X-Total-Count': String(all.length),
        });
      };
      if (g === '/version') return send(200, { version: '1.27.0' });
      if (g === '/user') return send(200, user('ada'));
      const repo = '/repos/acme/demo';
      if (g === repo)
        return send(200, { id: 5, full_name: 'acme/demo', allow_merge_commits: true, allow_squash_merge: true, allow_rebase: true });
      if (g === `${repo}/pulls`)
        return send(200, gt.pulls.filter((x) => url.searchParams.get('state') === 'all' || x.state === 'open').map(giteaPull));
      if (g.startsWith(`${repo}/branches/`))
        return send(200, { name: g.split('/').pop(), protected: false, commit: { id: 'b'.repeat(40) } });
      if (g.startsWith(`${repo}/commits/`) && g.endsWith('/status')) return send(200, { state: '', total_count: 0, statuses: [] });
      if (g.startsWith(`${repo}/commits/`) && g.endsWith('/statuses')) return send(200, []);
      if (g === `${repo}/actions/runs`) return send(200, { workflow_runs: [], total_count: 0 });
      m = g.match(/^\/repos\/acme\/demo\/pulls\/comments\/(\d+)\/(resolve|unresolve)$/);
      if (m) {
        const c = gt.pulls.flatMap((x) => x.reviews.flatMap((r) => r.comments)).find((c) => c.id === Number(m[1]));
        if (!c) return send(404, { message: 'comment not found' });
        c.resolved = m[2] === 'resolve';
        return send(204);
      }
      m = g.match(/^\/repos\/acme\/demo\/(pulls|issues)\/(\d+)(\/commits|\/files|\/reviews|\/reviews\/\d+\/comments|\/comments)?$/);
      if (m) {
        const pull = gt.pulls.find((x) => x.number === Number(m[2]));
        if (!pull) return send(404, { message: "The target couldn't be found." });
        const rest = m[3];
        if (m[1] === 'issues' && rest === '/comments')
          return send(
            200,
            pull.talk.map((c) => ({ id: c.id, user: user(c.user), body: c.body, created_at: at, updated_at: at })),
          );
        if (rest === '/commits')
          return page(
            [...pull.commits].reverse().map((c) => ({
              sha: c.sha,
              html_url: `${web}/acme/demo/commit/${c.sha}`,
              commit: { message: c.message, author: { name: c.author, email: 'x@example.org', date: c.date } },
              author: c.login ? user(c.login) : null,
            })),
          );
        if (rest === '/files')
          return page(
            pull.files.map((f) => ({
              filename: f.path,
              previous_filename: f.before ?? '',
              status: f.status ?? 'changed',
              additions: f.additions ?? 0,
              deletions: f.deletions ?? 0,
            })),
          );
        if (rest === '/reviews' && method === 'POST') {
          // One review of the app's: its comments on their lines, on the commit it says.
          const b = json();
          const id = 100 + pull.reviews.length;
          const state = { APPROVED: 'APPROVED', REQUEST_CHANGES: 'REQUEST_CHANGES' }[b.event] ?? 'COMMENT';
          const made = {
            id,
            user: 'ada',
            state,
            body: b.body,
            commit: b.commit_id,
            at: new Date().toISOString().replace(/\.\d+Z$/, 'Z'),
            comments: (b.comments ?? []).map((c, i) => ({
              id: id * 10 + i,
              path: c.path,
              body: c.body,
              user: 'ada',
              position: c.new_position ?? 0,
              original_position: c.old_position ?? 0,
            })),
          };
          pull.reviews.push(made);
          return send(200, review(made));
        }
        if (rest === '/reviews') return send(200, pull.reviews.map(review));
        if (rest?.startsWith('/reviews/')) {
          const r = pull.reviews.find((x) => x.id === Number(rest.split('/')[2]));
          return r
            ? send(
                200,
                r.comments.map((c) => comment(r, c)),
              )
            : send(404, { message: 'review not found' });
        }
        if (m[1] === 'pulls' && !rest) return send(200, giteaPull(pull));
      }
      return send(404, { message: `fake Gitea: no route ${method} ${g}` });
    }

    // ---------- Azure DevOps (ESC-241): the organization acme, its project and repository demo ----------
    const az = db.azure;
    m = p.match(/^\/__azure\/pulls\/(\d+)$/);
    if (m) {
      let pull = az.pulls.find((x) => x.id === Number(m[1]));
      const set = json() ?? {};
      // One the test opens itself (ESC-39): with its title, as Azure keeps it.
      if (!pull && set.title) {
        pull = { id: Number(m[1]), status: 'active', draft: false, checks: 'SUCCESS', changesRequested: false, base: 'main' };
        az.pulls.push(pull);
      }
      if (!pull) return send(404, { message: 'TF401180: The requested pull request was not found.' });
      Object.assign(pull, set);
      return send(200, pull);
    }
    if (p.startsWith('/azure/')) {
      const a = p.slice('/azure'.length).toLowerCase();
      const azPull = (x) => ({
        pullRequestId: x.id,
        status: x.status,
        isDraft: x.draft,
        title: x.title,
        description: x.description,
        sourceRefName: `refs/heads/${x.head}`,
        targetRefName: `refs/heads/${x.base}`,
        mergeStatus: 'succeeded',
        lastMergeSourceCommit: { commitId: x.sha ?? `sha${x.id}` },
        lastMergeTargetCommit: { commitId: x.baseSha ?? `base${x.id}` },
        labels: (x.labels ?? []).map((name) => ({ name, active: true })),
        creationDate: '2026-12-01T09:00:00Z',
        createdBy: { displayName: x.author ?? 'Ada Lovelace', uniqueName: 'ada@acme.dev' },
        reviewers: x.changesRequested ? [{ id: 'bob-id', displayName: 'Bob Martin', uniqueName: 'bob@acme.dev', vote: -5 }] : [],
        autoCompleteSetBy: null,
        // No webUrl, as Azure's lists of pull requests (and often its reads) say it (ESC-437).
        repository: { id: 'repo-demo', name: 'demo', project: { id: 'project-demo', name: 'demo' } },
      });
      if (a === '/acme/_apis/connectiondata')
        return send(200, {
          authenticatedUser: {
            id: 'ada-id',
            descriptor: 'Microsoft.IdentityModel.Claims.ClaimsIdentity;acme\\ada@acme.dev',
            providerDisplayName: 'Ada Lovelace',
            properties: { Account: { $type: 'System.String', $value: 'ada@acme.dev' } },
          },
        });
      const repo = '/acme/demo/_apis/git/repositories/demo';
      if (a === `${repo}/pullrequests` && method === 'POST') {
        const b = json();
        const pull = {
          id: 101 + az.pulls.length,
          title: b.title,
          description: b.description,
          head: b.sourceRefName.replace('refs/heads/', ''),
          base: b.targetRefName.replace('refs/heads/', ''),
          draft: !!b.isDraft,
          status: 'active',
          checks: 'PENDING',
          changesRequested: false,
        };
        az.pulls.push(pull);
        return send(201, azPull(pull));
      }
      if (a === `${repo}/pullrequests`) {
        const ref = url.searchParams.get('searchCriteria.sourceRefName');
        // Without a branch: the open ones, as the view « Pull requests » asks them.
        if (!ref) return send(200, { value: az.pulls.filter((x) => x.status === 'active').map(azPull) });
        return send(200, { value: az.pulls.filter((x) => `refs/heads/${x.head}` === ref).map(azPull) });
      }
      m = a.match(
        /^\/acme\/demo\/_apis\/git\/repositories\/demo\/pullrequests\/(\d+)(\/threads|\/statuses|\/commits|\/iterations|\/iterations\/\d+\/changes|\/threads\/\d+)?$/,
      );
      if (m) {
        const pull = az.pulls.find((x) => x.id === Number(m[1]));
        if (!pull) return send(404, { message: 'TF401180: The requested pull request was not found.' });
        if (m[2] === '/statuses') return send(200, { value: [] });
        // A pull request read whole (ESC-39): its commits (the newest first, as Azure lists them), its one iteration on
        // its tip, its files, and its threads written by the test (`threads`), answered and reopened by the app.
        if (m[2] === '/commits')
          return send(200, {
            value: [...(pull.commits ?? [])]
              .reverse()
              .map((c) => ({ commitId: c.sha, comment: c.message, author: { name: c.author, date: c.date } })),
          });
        if (m[2] === '/iterations')
          return send(200, { value: [{ id: 1, sourceRefCommit: { commitId: pull.sha ?? `sha${pull.id}` } }], count: 1 });
        if (m[2]?.endsWith('/changes'))
          return send(200, {
            changeEntries: (pull.changes ?? []).map((c, i) => ({
              changeTrackingId: i + 1,
              changeType: c.type ?? 'edit',
              item: { path: `/${c.path}` },
            })),
          });
        if (pull.threads && m[2] === '/threads' && method === 'POST') {
          const b = json();
          const id = 100 + pull.threads.length;
          pull.threads.push({
            id,
            status: b.status,
            threadContext: b.threadContext,
            comments: b.comments.map((c, i) => ({ ...c, id: i + 1, author: { displayName: 'Ada Lovelace' } })),
          });
          return send(200, { id });
        }
        if (pull.threads && m[2]?.startsWith('/threads/')) {
          const t = pull.threads.find((x) => x.id === Number(m[2].slice('/threads/'.length)));
          if (!t) return send(404, { message: 'TF401181: The thread was not found.' });
          Object.assign(t, json() ?? {});
          return send(200, { id: t.id });
        }
        if (pull.threads && m[2] === '/threads') return send(200, { value: pull.threads });
        if (m[2] === '/threads') {
          const thread = {
            id: 1,
            status: 'active',
            threadContext: { filePath: '/src/app.ts', rightFileStart: { line: 1, offset: 1 } },
            comments: [{ id: 1, author: { displayName: 'Bob Martin' }, content: 'Ce nom est peu clair.', commentType: 'text' }],
          };
          return send(200, { value: pull.changesRequested ? [thread] : [] });
        }
        return send(200, azPull(pull));
      }
      if (a === '/acme/demo/_apis/policy/evaluations') {
        const n = Number(url.searchParams.get('artifactId')?.split('/').pop());
        const pull = az.pulls.find((x) => x.id === n);
        const status = { FAILURE: 'rejected', SUCCESS: 'approved' }[pull?.checks] ?? 'running';
        return send(200, {
          value: [
            {
              configuration: {
                type: { id: '0609b952-1397-4640-95ec-e00a01b2c241', displayName: 'Build' },
                settings: { displayName: 'test', buildDefinitionId: 3 },
              },
              status,
              context: { buildId: 77 },
            },
          ],
        });
      }
      if (a === '/acme/demo/_apis/build/builds') return send(200, { value: [] });
      if (a === '/acme/demo/_apis/build/builds/77/timeline')
        return send(200, { records: [{ type: 'Task', name: 'npm test', result: 'failed', log: { id: 5 } }] });
      if (a === '/acme/demo/_apis/build/builds/77/logs/5') return send.text(200, 'npm test\nFAIL src/app.test.ts\n  expected 2, got 1\n');

      // ---------- Azure Boards (ESC-242): the projects of acme, the work items of demo ----------
      if (a === '/acme/_apis/projects')
        return send(200, {
          count: 2,
          value: [
            { id: 'project-demo', name: 'demo', state: 'wellFormed' },
            { id: 'project-mobile', name: 'Mobile', state: 'wellFormed' },
          ],
        });
      const st = (name, category) => ({ name, color: '007acc', category });
      const agile = [
        st('New', 'Proposed'),
        st('Active', 'InProgress'),
        st('Resolved', 'Resolved'),
        st('Closed', 'Completed'),
        st('Removed', 'Removed'),
      ];
      if (a === '/acme/demo/_apis/wit/workitemtypes')
        return send(200, {
          count: 3,
          value: ['User Story', 'Bug', 'Task'].map((name) => ({ name, isDisabled: false, states: agile })),
        });
      if (a === '/acme/demo/_apis/wit/tags') return send(200, { value: [{ id: 't1', name: 'facturation' }] });
      const person = (name) => (name ? { displayName: name, uniqueName: 'ada@acme.dev' } : undefined);
      const azItem = (i) => ({
        id: i.id,
        rev: 1,
        fields: {
          'System.Id': i.id,
          'System.WorkItemType': i.type,
          'System.State': i.state,
          'System.Title': i.title,
          'System.Tags': i.tags,
          'System.AssignedTo': person(i.assigned),
          'System.CreatedBy': person('Grace Hopper'),
          'System.Description': i.description,
          'Microsoft.VSTS.TCM.ReproSteps': i.reproSteps,
          'Microsoft.VSTS.Common.AcceptanceCriteria': i.acceptance,
        },
      });
      if (a === '/acme/demo/_apis/wit/wiql' && method === 'POST') {
        const q = json()?.query ?? '';
        const closed = (q.match(/NOT IN \(([^)]*)\)/)?.[1] ?? '').split(', ');
        const types = q.match(/\[System\.WorkItemType\] IN \(([^)]*)\)/)?.[1].split(', ');
        const id = q.match(/\[System\.Id\] = (\d+)/)?.[1];
        const title = q
          .match(/\[System\.Title\] CONTAINS '((?:[^']|'')*)'/)?.[1]
          .replaceAll("''", "'")
          .toLowerCase();
        const found = az.items.filter(
          (i) =>
            !closed.includes(`'${i.state}'`) &&
            (!types || types.includes(`'${i.type}'`)) &&
            (!q.includes('@Me') || i.assigned === 'Ada Lovelace') &&
            (!id || i.id === Number(id)) &&
            (!title || i.title.toLowerCase().includes(title)),
        );
        return send(200, { queryType: 'flat', workItems: found.map((i) => ({ id: i.id })) });
      }
      if (a === '/acme/demo/_apis/wit/workitems') {
        const ids = (url.searchParams.get('ids') ?? '').split(',').map(Number);
        return send(200, { value: az.items.filter((i) => ids.includes(i.id)).map(azItem) });
      }
      m = a.match(/^\/acme\/demo\/_apis\/wit\/workitems\/(\d+)(\/comments)?$/);
      if (m) {
        const item = az.items.find((i) => i.id === Number(m[1]));
        if (!item) return send(404, { message: `TF401232: Work item ${m[1]} does not exist.` });
        if (m[2]) return send(200, { workItemId: item.id, commentId: db.writes.length, text: json()?.text });
        if (method === 'PATCH') {
          for (const op of json() ?? []) if (op.path === '/fields/System.State') item.state = op.value;
        }
        return send(200, azItem(item));
      }
      return send(404, { message: `Not Found: ${method} ${p}` });
    }

    // ---------- Bitbucket Cloud (ESC-50): the workspace acme, its repository demo, under /bitbucket/2.0 ----------
    // POST /__bitbucket/pulls/<n> sets a pull request (with its title, it is made): { title, description, head, sha,
    // commits: [{ sha, message, author, date }], files: [{ path, status, old, added, removed }], comments: [the API's] }.
    const bb = db.bitbucket;
    m = p.match(/^\/__bitbucket\/pulls\/(\d+)$/);
    if (m) {
      let pull = bb.pulls.find((x) => x.id === Number(m[1]));
      const set = json() ?? {};
      if (!pull && set.title) {
        pull = { id: Number(m[1]), state: 'OPEN', draft: false, base: 'main', commits: [], files: [], comments: [], verdicts: [] };
        bb.pulls.push(pull);
      }
      if (!pull) return send(404, { type: 'error', error: { message: 'Pull request not found' } });
      Object.assign(pull, set);
      return send(200, pull);
    }
    if (p.startsWith('/bitbucket/2.0/')) {
      const b = p.slice('/bitbucket/2.0'.length);
      const self = `http://${headers.host}/bitbucket/2.0`;
      const repo = '/repositories/acme/demo';
      const repository = { type: 'repository', full_name: 'acme/demo', name: 'demo' };
      const bbPull = (x) => ({
        type: 'pullrequest',
        id: x.id,
        title: x.title,
        description: x.description ?? '',
        state: x.state,
        draft: x.draft,
        created_on: '2026-12-01T09:00:00.000000+00:00',
        updated_on: x.updated ?? '2026-12-01T09:30:00.000000+00:00',
        author: { type: 'user', nickname: x.author ?? 'bob', display_name: 'Bob Martin' },
        source: { branch: { name: x.head }, commit: { type: 'commit', hash: (x.sha ?? '').slice(0, 12) }, repository },
        destination: { branch: { name: x.base }, commit: { type: 'commit', hash: (x.baseSha ?? '0f9e8d7c6b5a').slice(0, 12) }, repository },
        participants: x.verdicts.map((v) => ({
          type: 'participant',
          role: 'REVIEWER',
          approved: v === 'approve',
          state: v === 'approve' ? 'approved' : 'changes_requested',
          user: { type: 'user', nickname: 'ada', display_name: 'Ada Lovelace' },
        })),
        links: { html: { href: `https://bitbucket.org/acme/demo/pull-requests/${x.id}` } },
      });
      if (b === '/user') return send(200, { type: 'user', account_id: '557058:ada', nickname: 'ada', display_name: 'Ada Lovelace' });
      if (b === repo) return send(200, { ...repository, parent: null });
      if (b === `${repo}/pullrequests`) {
        const q = url.searchParams.get('q') ?? '';
        const branch = q.match(/source\.branch\.name="([^"]*)"/)?.[1];
        const states = url.searchParams.getAll('state');
        const found = bb.pulls.filter((x) => (!branch || x.head === branch) && (!states.length || states.includes(x.state)));
        return send(200, { pagelen: 50, values: found.map(bbPull) });
      }
      if (b === `${repo}/environments` || b === `${repo}/deployments`) return send(200, { pagelen: 100, values: [] });
      m = b.match(/^\/repositories\/acme\/demo\/pullrequests\/(\d+)(\/[a-z-]+)?(?:\/(\d+))?(\/resolve)?$/);
      if (m) {
        const pull = bb.pulls.find((x) => x.id === Number(m[1]));
        if (!pull) return send(404, { type: 'error', error: { message: 'Pull request not found' } });
        const [, , part, id, resolve] = m;
        if (!part) return send(200, bbPull(pull));
        if (part === '/statuses') return send(200, { pagelen: 100, values: [] });
        // Its commits the newest first, one a page: the client follows `next`.
        if (part === '/commits') {
          const all = [...pull.commits].reverse();
          const page = Number(url.searchParams.get('page') ?? '1');
          const c = all[page - 1];
          return send(200, {
            pagelen: 1,
            page,
            values: c
              ? [
                  {
                    type: 'commit',
                    hash: c.sha,
                    message: c.message,
                    date: c.date,
                    author: { type: 'author', raw: `${c.author} <${c.author.toLowerCase().replace(/ /g, '.')}@acme.dev>` },
                    links: { html: { href: `https://bitbucket.org/acme/demo/commits/${c.sha}` } },
                  },
                ]
              : [],
            ...(page < all.length ? { next: `${self}${repo}/pullrequests/${pull.id}/commits?pagelen=100&page=${page + 1}` } : {}),
          });
        }
        if (part === '/diffstat')
          return send(200, {
            pagelen: 500,
            values: pull.files.map((f) => ({
              type: 'diffstat',
              status: f.status ?? 'modified',
              lines_added: f.added ?? 0,
              lines_removed: f.removed ?? 0,
              old: f.status === 'added' ? null : { path: f.old ?? f.path, type: 'commit_file' },
              new: f.status === 'removed' ? null : { path: f.path, type: 'commit_file' },
            })),
          });
        if (part === '/approve' || part === '/request-changes') {
          pull.verdicts.push(part.slice(1));
          return send(200, { approved: part === '/approve', state: part === '/approve' ? 'approved' : 'changes_requested' });
        }
        if (part === '/comments' && id && resolve) {
          const c = pull.comments.find((x) => x.id === Number(id));
          if (!c) return send(404, { type: 'error', error: { message: 'Comment not found' } });
          if (method === 'DELETE') {
            c.resolution = null;
            return send(204);
          }
          c.resolution = { type: 'comment_resolution', user: { nickname: 'ada' }, created_on: '2026-12-01T12:00:00+00:00' };
          return send(200, c.resolution);
        }
        if (part === '/comments' && !id && method === 'POST') {
          const body = json() ?? {};
          const c = {
            type: 'pullrequest_comment',
            id: 500 + pull.comments.length,
            content: { raw: body.content?.raw ?? '' },
            user: { type: 'user', nickname: 'ada', display_name: 'Ada Lovelace' },
            created_on: '2026-12-02T10:00:00+00:00',
            updated_on: '2026-12-02T10:00:00+00:00',
            deleted: false,
            inline: body.inline ?? null,
            parent: body.parent ?? null,
            resolution: null,
          };
          pull.comments.push(c);
          pull.updated = '2026-12-02T10:00:00.000000+00:00';
          return send(201, c);
        }
        if (part === '/comments' && !id) return send(200, { pagelen: 100, values: pull.comments });
      }
      return send(404, { type: 'error', error: { message: `Not Found: ${method} ${p}` } });
    }

    // ---------- GitHub ----------
    const g = db.github;
    const ghIssue = (i) => ({
      number: i.number,
      title: i.title,
      body: i.body,
      state: i.state,
      html_url: `https://github.com/acme/demo/issues/${i.number}`,
      labels: i.labels.map((name) => ({ name })),
      assignee: i.assignee ? { login: i.assignee } : null,
    });
    // ---------- GitHub's pull requests (ESC-64) ----------
    // The deployments of the environments a test wants (ESC-67), newest first.
    if (p === '/__github/deployments') {
      g.deployments = (json() ?? []).map((d, i) => ({ id: 1001 + i, ...d }));
      return send(200, g.deployments);
    }
    // ---------- The CI of a branch without a pull request (ESC-63) ----------
    m = p.match(/^\/__github\/branches\/(.+)$/);
    if (m) {
      g.branches[decodeURIComponent(m[1])] = json() ?? {};
      return send(200, g.branches[decodeURIComponent(m[1])]);
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/commits\/(.+)\/(check-runs|status)$/);
    if (m && !/^sha\d+$/.test(m[1])) {
      const b = g.branches[decodeURIComponent(m[1])];
      const failed = b?.checks === 'FAILURE';
      if (m[2] === 'status')
        return send(200, {
          statuses:
            failed && b?.thirdParty ? [{ context: 'ci/jenkins', state: 'failure', target_url: 'https://jenkins.example.com/job/9' }] : [],
        });
      if (!b) return send(200, { total_count: 0, check_runs: [] });
      const running = b.checks === 'PENDING';
      const at = (h) => new Date(Date.now() - h * 3600_000).toISOString();
      return send(200, {
        check_runs: [
          {
            id: 91,
            name: 'test',
            status: running ? 'in_progress' : 'completed',
            conclusion: running ? null : failed ? 'failure' : 'success',
            started_at: at(2.6),
            completed_at: running ? null : at(2.5),
            html_url: 'https://github.com/acme/demo/actions/runs/9/job/91',
            app: { slug: 'github-actions' },
          },
          {
            id: 92,
            name: 'lint',
            status: 'completed',
            conclusion: 'success',
            started_at: at(2.6),
            completed_at: at(2.59),
            html_url: 'https://github.com/acme/demo/actions/runs/9/job/92',
            app: { slug: 'github-actions' },
          },
        ],
      });
    }
    if (p === '/github/repos/acme/demo/actions/jobs/91/logs')
      return send.text(
        200,
        '##[group]Run npm test\nnpm test\n\x1b[31mFAIL\x1b[0m src/main.test.ts\n##[error]Process completed with exit code 1.\n',
      );
    if (p === '/github/repos/acme/demo/actions/jobs/91') return send(200, { id: 91, run_id: 9 });
    if (p === '/github/repos/acme/demo/actions/runs/9/rerun-failed-jobs' && method === 'POST') {
      for (const b of Object.values(g.branches)) if (b.checks === 'FAILURE') b.checks = 'PENDING';
      return send(201, {});
    }
    m = p.match(/^\/__github\/pulls\/(\d+)$/);
    if (m) {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      if (!pull) return send(404, { message: 'Not Found' });
      Object.assign(pull, json() ?? {});
      return send(200, pull);
    }
    // Answers held back (ESC-488): `description` the reads of a pull request's description, `mergedPulls` the reads of a
    // merged one, in ms; each answer is computed when asked and sent later, older than what comes since (a race of reads).
    if (p === '/__github/delays') {
      g.delays = json() ?? {};
      return send(200, g.delays);
    }
    const lag = (ms) => (ms ? (status, value) => void setTimeout(() => send(status, value), ms) : send);
    if (p === '/__github/repo') {
      Object.assign(g.repo, json() ?? {});
      return send(200, g.repo);
    }
    if (p === '/github/repos/acme/demo' && method === 'GET') return send(200, { full_name: 'acme/demo', ...g.repo });
    // « Merger » (ESC-62): merged when its CI is green, refused else, as a required check would.
    m = p.match(/^\/github\/repos\/acme\/demo\/pulls\/(\d+)\/merge$/);
    if (m && method === 'PUT') {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      if (!pull) return send(404, { message: 'Not Found' });
      // ESC-488: refused as a token without the right, a conflict, a review the base requires.
      if (pull.writeStatus === 403) return send(403, { message: 'Resource not accessible by personal access token' });
      if (pull.mergeable === 'CONFLICTING') return send(405, { message: 'Pull Request is not mergeable' });
      if (pull.reviewRequired && !(pull.approvals || pull.approved))
        return send(405, { message: 'At least 1 approving review is required by reviewers with write access.' });
      if (pull.checks !== 'SUCCESS') return send(405, { message: 'Required status check "test" is expected.' });
      pull.state = 'MERGED';
      pull.mergedWith = json()?.merge_method;
      return send(200, { merged: true, message: 'Pull Request successfully merged' });
    }
    // A pull request's threads, as a test sets them (`threadsWhole`), else the one a request for changes opens: kept on
    // it once written to (`kept`), so that the writes of ESC-474 change them.
    const threadsOf = (x, kept = false) => {
      const ts =
        x.threadsWhole ??
        (x.changesRequested
          ? [{ id: 'PRRT_1', path: 'src/app.ts', line: 1, comments: [{ id: 1, author: 'bob', body: 'Ce nom est peu clair.' }] }]
          : []);
      if (kept) x.threadsWhole = ts;
      return ts;
    };
    // A write refused as GitHub says it (`writeStatus`: 403 without the right, 429 the limit, 503 out of reach).
    const writeRefusal = (x) => {
      const status = x.writeStatus;
      if (!status) return null;
      const message =
        status === 403
          ? 'Resource not accessible by personal access token'
          : status === 429
            ? 'API rate limit exceeded for user ID 1.'
            : status === 404
              ? 'Not Found'
              : 'Service Unavailable';
      return { status, body: { message } };
    };
    // « Ta relecture » (ESC-494): the last verdict of the reviews the token's account (`ada`) gave on it, a comment aside.
    const mineSays = (x) => (x.given ?? []).filter((r) => r.event !== 'COMMENT').at(-1)?.event;
    const node = (x) => ({
      number: x.number,
      url: `https://github.com/${x.repo ?? 'acme/demo'}/pull/${x.number}`,
      title: x.title,
      state: x.state,
      isDraft: x.draft,
      headRefName: x.head,
      baseRefName: x.base,
      mergeable: x.mergeable ?? 'MERGEABLE',
      isCrossRepository: (x.headRepo ?? x.repo ?? 'acme/demo') !== (x.repo ?? 'acme/demo'),
      headRepository: { nameWithOwner: x.headRepo ?? x.repo ?? 'acme/demo' },
      autoMergeRequest: x.autoMerge ? { enabledAt: '2026-11-02T10:00:00Z' } : null,
      author: { login: x.author ?? 'ada' },
      createdAt: x.createdAt ?? new Date(Date.now() - 2 * 3600_000).toISOString(),
      // `approvals` APPROVED reviews beside a CHANGES_REQUESTED one (`approved`: one, without changes asked); `threads` open threads (one with changes asked, by default);
      // `reviewers` the logins whose review is asked (ESC-65).
      latestOpinionatedReviews: {
        nodes: [
          ...(x.changesRequested || mineSays(x) === 'REQUEST_CHANGES' ? [{ state: 'CHANGES_REQUESTED' }] : []),
          ...Array.from({ length: x.approvals ?? (x.approved && !x.changesRequested ? 1 : 0) }, () => ({ state: 'APPROVED' })),
          ...(mineSays(x) === 'APPROVE' ? [{ state: 'APPROVED' }] : []),
        ],
      },
      reviewThreads: { nodes: Array.from({ length: x.threads ?? (x.changesRequested ? 1 : 0) }, () => ({ isResolved: false })) },
      reviewRequests: { nodes: (x.reviewers ?? []).map((login) => ({ requestedReviewer: { login } })) },
      commits: { nodes: [{ commit: { statusCheckRollup: { state: x.checks } } }] },
      // Merged: the commit its merge made (ESC-67), as a test sets it.
      mergeCommit: x.state === 'MERGED' && x.mergeCommit ? { oid: x.mergeCommit } : null,
    });
    if (p === '/github/graphql') {
      const q = json() ?? {};
      if (q.operationName === 'PullsOfBranch')
        return send(200, {
          data: {
            repository: {
              pullRequests: {
                nodes: g.pulls
                  .filter((x) => x.head === q.variables.branch && (x.repo ?? 'acme/demo') === `${q.variables.owner}/${q.variables.name}`)
                  .reverse()
                  .map(node),
              },
            },
          },
        });
      // Pull requests by their numbers (the tickets « En revue », ESC-59): one alias each, `p<n>: pullRequest(number: n)`.
      if (q.operationName === 'Pulls') {
        const repository = {};
        for (const [, n] of (q.query ?? '').matchAll(/p(\d+): pullRequest\(number:/g)) {
          const x = g.pulls.find((y) => y.number === Number(n));
          repository[`p${n}`] = x ? node(x) : null;
        }
        const merged = Object.values(repository).some((x) => x?.state === 'MERGED');
        return lag(merged ? g.delays?.mergedPulls : 0)(200, { data: { repository } });
      }
      // The project's open pull requests (ESC-305), the most recent first.
      if (q.operationName === 'OpenPulls')
        return send(200, {
          data: {
            repository: {
              pullRequests: {
                nodes: g.pulls
                  .filter((x) => x.state === 'OPEN' && (x.repo ?? 'acme/demo') === `${q.variables.owner}/${q.variables.name}`)
                  .reverse()
                  .map(node),
              },
            },
          },
        });
      // « Merger quand c'est vert » (ESC-62): GitHub's auto-merge, refused when the repository does not allow it.
      if (q.operationName === 'PullRequestId') {
        const x = g.pulls.find((y) => y.number === q.variables.number);
        return send(200, { data: { repository: { pullRequest: x ? { id: `PR_${x.number}` } : null } } });
      }
      if (q.operationName === 'EnableAutoMerge') {
        const x = g.pulls.find((y) => `PR_${y.number}` === q.variables.id);
        if (!x || !g.repo.allow_auto_merge)
          return send(200, {
            data: { enablePullRequestAutoMerge: null },
            errors: [{ message: 'Pull request Auto merge is not allowed for this repository' }],
          });
        x.autoMerge = q.variables.method;
        return send(200, {
          data: {
            enablePullRequestAutoMerge: { pullRequest: { number: x.number, autoMergeRequest: { enabledAt: '2026-11-02T10:00:00Z' } } },
          },
        });
      }
      if (q.operationName === 'RepoParent') {
        const parent = g.forks[`${q.variables.owner}/${q.variables.name}`];
        const [owner, name] = parent ? parent.split('/') : [];
        return send(200, { data: { repository: { parent: parent ? { name, owner: { login: owner } } : null } } });
      }
      if (q.operationName === 'Threads') {
        const x = g.pulls.find((y) => y.number === q.variables.number);
        const thread = {
          isResolved: false,
          path: 'src/app.ts',
          line: 1,
          // Written after the pull request opened, on the lines of its diff (ESC-61).
          comments: {
            nodes: [
              {
                databaseId: 1,
                author: { login: 'bob' },
                body: 'Ce nom est peu clair.',
                createdAt: new Date().toISOString(),
                diffHunk: '@@ -0,0 +1 @@\n+export const login = () => {};',
              },
            ],
          },
        };
        return send(200, { data: { repository: { pullRequest: { reviewThreads: { nodes: x?.changesRequested ? [thread] : [] } } } } });
      }
      // A pull request read whole (ESC-452): its threads with their lines, their answers and their state, as a test sets
      // them (`threadsWhole`: [{ id, path, line, startLine, originalLine, side, resolved, outdated, comments: [{ id,
      // author, body }] }]); by default the one a request for changes opens.
      if (q.operationName === 'PrThreads') {
        const x = g.pulls.find((y) => y.number === q.variables.number);
        const asked = x ? threadsOf(x) : [];
        const at = (s) => new Date(Date.parse('2026-11-14T09:00:00Z') + s * 60_000).toISOString();
        const nodes = asked.map((t) => ({
          id: t.id,
          isResolved: !!t.resolved,
          isOutdated: !!t.outdated,
          path: t.path,
          line: t.outdated ? null : t.line,
          startLine: t.startLine ?? null,
          originalLine: t.originalLine ?? t.line,
          diffSide: t.side ?? 'RIGHT',
          comments: {
            nodes: t.comments.map((c, i) => ({
              databaseId: c.id,
              author: { login: c.author },
              body: c.body,
              createdAt: at(i),
              lastEditedAt: null,
              diffHunk: i === 0 ? `@@ -0,0 +1 @@\n+${t.path}` : '',
            })),
          },
        }));
        return send(200, { data: { repository: { pullRequest: x ? { reviewThreads: { nodes } } : null } } });
      }
      // A thread resolved or opened again (ESC-474), in the name of the token's account; a thread it does not know is
      // GitHub's NOT_FOUND.
      if (q.operationName === 'ResolveThread' || q.operationName === 'UnresolveThread') {
        const field = q.operationName === 'ResolveThread' ? 'resolveReviewThread' : 'unresolveReviewThread';
        const x = g.pulls.find((y) => threadsOf(y).some((t) => t.id === q.variables.id));
        const refused = x && writeRefusal(x);
        if (refused) return send(refused.status, refused.body);
        const t = x && threadsOf(x, true).find((y) => y.id === q.variables.id);
        if (!t)
          return send(200, {
            data: { [field]: null },
            errors: [{ type: 'NOT_FOUND', message: `Could not resolve to a node with the global id of '${q.variables.id}'` }],
          });
        t.resolved = field === 'resolveReviewThread';
        return send(200, { data: { [field]: { thread: { id: t.id, isResolved: t.resolved } } } });
      }
      // The control of a pull request (ESC-488): where it stands for its merge, as GitHub sums it up from what a test set
      // (`draft`, `mergeable`, `behind`, `checks`, `reviewRequired`, `approvals`), its labels and its auto-merge.
      if (q.operationName === 'PrControl') {
        const x = g.pulls.find((y) => y.number === q.variables.number);
        if (!x) return send(200, { data: { repository: { deleteBranchOnMerge: false, pullRequest: null } } });
        const approvals = (x.approvals ?? (x.approved && !x.changesRequested ? 1 : 0)) + (mineSays(x) === 'APPROVE' ? 1 : 0);
        const decision =
          x.changesRequested || mineSays(x) === 'REQUEST_CHANGES'
            ? 'CHANGES_REQUESTED'
            : approvals > 0
              ? 'APPROVED'
              : x.reviewRequired
                ? 'REVIEW_REQUIRED'
                : null;
        const state = x.draft
          ? 'DRAFT'
          : x.mergeable === 'CONFLICTING'
            ? 'DIRTY'
            : x.behind
              ? 'BEHIND'
              : decision === 'REVIEW_REQUIRED' || decision === 'CHANGES_REQUESTED'
                ? 'BLOCKED'
                : x.checks === 'FAILURE'
                  ? 'UNSTABLE'
                  : x.checks === 'PENDING'
                    ? 'BLOCKED'
                    : 'CLEAN';
        return send(200, {
          data: {
            repository: {
              deleteBranchOnMerge: !!g.repo.delete_branch_on_merge,
              pullRequest: {
                id: `PR_${x.number}`,
                mergeStateStatus: state,
                reviewDecision: decision,
                baseRefOid: 'base',
                headRefOid: `sha${x.number}`,
                labels: { nodes: (x.labels ?? []).map((name) => ({ name })) },
                autoMergeRequest: x.autoMerge ? { mergeMethod: typeof x.autoMerge === 'string' ? x.autoMerge : 'SQUASH' } : null,
              },
            },
          },
        });
      }
      // Who may review and the labels of acme/demo (ESC-488): `g.assignable`, `g.prLabels`.
      if (q.operationName === 'PrCandidates')
        return send(200, {
          data: {
            repository: {
              assignableUsers: { nodes: g.assignable.map((login) => ({ login })) },
              labels: { nodes: g.prLabels },
            },
          },
        });
      // A draft made ready, ready made a draft, its branch updated, its auto-merge off (ESC-488); `writeStatus` refuses
      // them as GitHub's GraphQL says it, a conflict refuses the update.
      const control = { MarkReady: 'markPullRequestReadyForReview', ConvertToDraft: 'convertPullRequestToDraft' };
      if (control[q.operationName] || q.operationName === 'UpdateBranch' || q.operationName === 'DisableAutoMerge') {
        const x = g.pulls.find((y) => `PR_${y.number}` === q.variables.id);
        const field =
          control[q.operationName] ?? (q.operationName === 'UpdateBranch' ? 'updatePullRequestBranch' : 'disablePullRequestAutoMerge');
        if (!x) return send(200, { data: { [field]: null }, errors: [{ type: 'NOT_FOUND', message: 'Could not resolve to a node' }] });
        if (x.writeStatus === 403)
          return send(200, {
            data: { [field]: null },
            errors: [{ type: 'FORBIDDEN', message: 'Resource not accessible by personal access token' }],
          });
        if (q.operationName === 'UpdateBranch') {
          if (x.mergeable === 'CONFLICTING')
            return send(200, {
              data: { [field]: null },
              errors: [{ type: 'UNPROCESSABLE', message: 'merge conflict between base and head' }],
            });
          x.behind = false;
          x.updatedWith = q.variables.method;
          x.checks = 'PENDING';
          return send(200, { data: { [field]: { pullRequest: { number: x.number } } } });
        }
        if (q.operationName === 'DisableAutoMerge') {
          x.autoMerge = null;
          return send(200, { data: { [field]: { pullRequest: { number: x.number } } } });
        }
        x.draft = q.operationName === 'ConvertToDraft';
        return send(200, { data: { [field]: { pullRequest: { isDraft: x.draft } } } });
      }
      return send(200, { data: null, errors: [{ message: `unknown operation ${q.operationName}` }] });
    }
    // A comment on lines of a pull request, and an answer in a thread (ESC-474): a thread of `threadsWhole` more, an
    // answer under it, as the token's account (`ada`). `writeStatus` on the pull request refuses them (403, 429, 503).
    m = p.match(/^\/github\/repos\/acme\/demo\/pulls\/(\d+)\/comments(?:\/(\d+)\/replies)?$/);
    if (m && method === 'POST') {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      if (!pull) return send(404, { message: 'Not Found' });
      const refused = writeRefusal(pull);
      if (refused) return send(refused.status, refused.body);
      const b = json() ?? {};
      const threads = threadsOf(pull, true);
      const id = 1000 + db.writes.length;
      if (m[2]) {
        const t = threads.find((y) => y.comments.some((c) => c.id === Number(m[2])));
        if (!t) return send(404, { message: 'Not Found' });
        t.comments.push({ id, author: 'ada', body: b.body });
        return send(201, { id });
      }
      threads.push({
        id: `PRRT_${id}`,
        path: b.path,
        line: b.line,
        startLine: b.start_line ?? null,
        side: b.side ?? 'RIGHT',
        commit: b.commit_id,
        comments: [{ id, author: 'ada', body: b.body }],
      });
      return send(201, { id });
    }
    // The control of a pull request (ESC-488): reviewers asked and taken back, labels put and taken off, one job run
    // again, a branch deleted, how far behind its base it is; `writeStatus` refuses the writes.
    m = p.match(/^\/github\/repos\/acme\/demo\/(?:pulls|issues)\/(\d+)\/(requested_reviewers|labels)(?:\/(.+))?$/);
    if (m && method !== 'GET' && g.pulls.some((x) => x.number === Number(m[1]))) {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      const refused = writeRefusal(pull);
      if (refused) return send(refused.status, refused.body);
      if (m[2] === 'requested_reviewers') {
        const asked = json()?.reviewers ?? [];
        pull.reviewers =
          method === 'DELETE'
            ? (pull.reviewers ?? []).filter((r) => !asked.includes(r))
            : [...new Set([...(pull.reviewers ?? []), ...asked])];
        return send(method === 'DELETE' ? 200 : 201, { number: pull.number });
      }
      pull.labels =
        method === 'DELETE'
          ? (pull.labels ?? []).filter((l) => l !== decodeURIComponent(m[3] ?? ''))
          : [...new Set([...(pull.labels ?? []), ...(json()?.labels ?? [])])];
      pull.updatedAt = new Date().toISOString();
      return send(
        200,
        pull.labels.map((name) => ({ name })),
      );
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/actions\/jobs\/(\d+)\/rerun$/);
    if (m && method === 'POST') {
      for (const x of g.pulls) if (x.checks === 'FAILURE') x.checks = 'PENDING';
      g.rerunJobs = [...(g.rerunJobs ?? []), Number(m[1])];
      return send(201, {});
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/git\/refs\/heads\/(.+)$/);
    if (m && method === 'DELETE') {
      g.deletedBranches = [...(g.deletedBranches ?? []), decodeURIComponent(m[1])];
      return send(204);
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/compare\/base\.\.\.sha(\d+)$/);
    if (m) {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      return send(200, { behind_by: pull?.behind ? 2 : 0, ahead_by: 1 });
    }
    // A comment of a pull request's conversation (ESC-474).
    m = p.match(/^\/github\/repos\/acme\/demo\/issues\/(\d+)\/comments$/);
    if (m && method === 'POST' && g.pulls.some((x) => x.number === Number(m[1]))) {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      const refused = writeRefusal(pull);
      if (refused) return send(refused.status, refused.body);
      const id = 1000 + db.writes.length;
      pull.conversation = [...(pull.conversation ?? []), { id, author: 'ada', body: json()?.body ?? '' }];
      return send(201, { id });
    }
    if (p === '/github/repos/acme/demo/pulls' && method === 'POST') {
      const b = json();
      const pull = {
        number: 101 + g.pulls.length,
        title: b.title,
        body: b.body,
        head: b.head,
        base: b.base,
        draft: !!b.draft,
        state: 'OPEN',
        checks: 'PENDING',
        changesRequested: false,
      };
      g.pulls.push(pull);
      return send(201, {
        number: pull.number,
        html_url: `https://github.com/acme/demo/pull/${pull.number}`,
        title: pull.title,
        state: 'open',
        draft: pull.draft,
        head: { ref: pull.head },
        base: { ref: pull.base },
      });
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/pulls\/(\d+)(\/reviews|\/commits|\/files)?$/);
    if (m) {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      if (!pull) return send(404, { message: 'Not Found' });
      // A pull request read whole (ESC-452): its commits (`commits`: [{ sha, message, author }], by default one of its
      // title) and its files as GitHub counts them (`files`: [{ filename, status, additions, deletions }]).
      if (m[2] === '/commits')
        return send(
          200,
          (pull.commits ?? [{ sha: `sha${pull.number}`, message: pull.title, author: pull.author ?? 'ada' }]).map((c) => ({
            sha: c.sha,
            html_url: `https://github.com/acme/demo/commit/${c.sha}`,
            author: { login: c.author },
            commit: { message: c.message, author: { name: c.author, date: '2026-11-14T09:00:00Z' } },
          })),
        );
      if (m[2] === '/files') return send(200, pull.files ?? []);
      // A review published (« Ta relecture », ESC-494), in the token's account: kept (`given`), its comments threads under
      // their lines, its author no longer asked; `writeStatus` refuses it, `reviewStatus: 422` says a line is gone.
      if (m[2] === '/reviews' && method === 'POST') {
        const refused = writeRefusal(pull);
        if (refused) return send(refused.status, refused.body);
        if (pull.reviewStatus === 422)
          return send(422, { message: 'Unprocessable Entity', errors: ['Line could not be resolved'], status: '422' });
        const b = json() ?? {};
        const id = 2000 + db.writes.length;
        pull.given = [...(pull.given ?? []), { id, event: b.event, body: b.body ?? '', submitted: new Date().toISOString() }];
        const threads = threadsOf(pull, true);
        for (const [i, c] of (b.comments ?? []).entries())
          threads.push({
            id: `PRRT_${id}_${i}`,
            path: c.path,
            line: c.line,
            startLine: c.start_line ?? null,
            side: c.side ?? 'RIGHT',
            comments: [{ id: id + i + 1, author: 'ada', body: c.body }],
          });
        pull.reviewers = (pull.reviewers ?? []).filter((r) => r !== 'ada');
        pull.updatedAt = new Date().toISOString();
        return send(200, { id });
      }
      if (m[2] && method === 'POST') return send(200, { id: 1 });
      if (m[2]) {
        const states = { APPROVE: 'APPROVED', REQUEST_CHANGES: 'CHANGES_REQUESTED', COMMENT: 'COMMENTED' };
        const mine = (pull.given ?? []).map((r) => ({
          id: r.id,
          user: { login: 'ada' },
          state: states[r.event] ?? 'COMMENTED',
          body: r.body,
          submitted_at: r.submitted,
        }));
        return send(200, [
          ...(pull.changesRequested ? [{ user: { login: 'bob' }, state: 'CHANGES_REQUESTED', body: 'Ajoute un test.' }] : []),
          ...mine,
        ]);
      }
      // Its description (ESC-452): `updatedAt` moves it, as a comment or a push does on GitHub.
      return lag(g.delays?.description)(200, {
        number: pull.number,
        body: pull.body ?? '',
        updated_at: pull.updatedAt ?? '2026-11-14T09:00:00Z',
        head: { sha: `sha${pull.number}`, ref: pull.head },
        base: { sha: 'base', ref: pull.base },
        labels: (pull.labels ?? []).map((name) => ({ name })),
        commits: (pull.commits ?? [1]).length,
        changed_files: (pull.files ?? []).length,
      });
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/commits\/sha(\d+)\/(check-runs|status)$/);
    if (m) {
      const pull = g.pulls.find((x) => x.number === Number(m[1]));
      const failed = pull?.checks === 'FAILURE';
      if (m[2] === 'status')
        return send(200, {
          statuses:
            failed && pull?.thirdParty
              ? [{ context: 'ci/jenkins', state: 'failure', target_url: 'https://jenkins.example.com/job/7' }]
              : [],
        });
      const running = pull?.checks === 'PENDING';
      // When they ran (ESC-305): `test` 2 min 30 s, `lint` 12 s.
      const at = (s) => new Date(Date.parse('2026-10-30T10:00:00Z') + s * 1000).toISOString();
      return send(200, {
        check_runs: [
          {
            id: 77,
            name: 'test',
            status: running ? 'in_progress' : 'completed',
            conclusion: running ? null : failed ? 'failure' : 'success',
            started_at: at(0),
            completed_at: running ? null : at(150),
            html_url: 'https://github.com/acme/demo/actions/runs/7/job/77',
            app: { slug: 'github-actions' },
          },
          {
            id: 78,
            name: 'lint',
            status: 'completed',
            conclusion: 'success',
            started_at: at(0),
            completed_at: at(12),
            html_url: 'https://github.com/acme/demo/actions/runs/7/job/78',
            app: { slug: 'github-actions' },
          },
        ],
      });
    }
    if (p === '/github/repos/acme/demo/actions/jobs/77/logs')
      return send.text(200, 'npm test\nFAIL src/app.test.ts\n  expected 2, got 1\n');
    // « Relancer les échecs » (ESC-305): the run of the failed job, run again.
    m = p.match(/^\/github\/repos\/acme\/demo\/actions\/jobs\/(\d+)$/);
    if (m) return send(200, { id: Number(m[1]), run_id: 7 });
    if (p === '/github/repos/acme/demo/actions/runs/7/rerun-failed-jobs' && method === 'POST') return send(201, {});
    // The deployments of a branch (ESC-305): a preview of each pull request's.
    if (p === '/github/repos/acme/demo/deployments') {
      const ref = url.searchParams.get('ref');
      // Without a branch, those of the environments (ESC-67), whatever their branch.
      if (!ref)
        return send(
          200,
          g.deployments.map((d) => ({
            id: d.id,
            environment: d.environment,
            sha: d.sha,
            ref: 'main',
            created_at: d.createdAt ?? new Date(Date.now() - 3600_000).toISOString(),
            creator: { login: d.author ?? 'ada' },
          })),
        );
      const pull = g.pulls.find((x) => x.head === ref);
      return send(200, pull ? [{ id: pull.number, environment: 'Preview', transient_environment: true }] : []);
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/deployments\/(\d+)\/statuses$/);
    if (m && g.deployments.some((d) => d.id === Number(m[1]))) {
      const d = g.deployments.find((x) => x.id === Number(m[1]));
      return send(200, [{ state: d.state ?? 'success', environment_url: d.url ?? '', log_url: d.log ?? '' }]);
    }
    if (m) return send(200, [{ state: 'success', environment_url: `https://demo-pr-${m[1]}.vercel.app` }]);
    m = p.match(/^\/github\/repos\/acme\/demo\/issues\/(\d+)\/comments$/);
    // The conversation under its description (`conversation`: [{ id, author, body }], ESC-452).
    if (m && method === 'GET' && g.pulls.some((x) => x.number === Number(m[1])))
      return send(
        200,
        (g.pulls.find((x) => x.number === Number(m[1])).conversation ?? []).map((c) => ({
          id: c.id,
          user: { login: c.author },
          body: c.body,
          created_at: '2026-11-14T09:30:00Z',
          updated_at: '2026-11-14T09:30:00Z',
        })),
      );

    if (p === '/github/user') return send(200, { login: 'ada' });
    if (p === '/github/user/repos') return send(200, [{ full_name: 'acme/demo' }, { full_name: 'ada/blog' }]);
    if (p === '/github/repos/acme/demo/labels')
      return send(
        200,
        g.labels.map((name) => ({ name })),
      );
    if (p === '/github/repos/acme/demo/issues') return send(200, g.issues.filter((i) => i.state === 'open').map(ghIssue));
    if (p === '/github/search/issues') {
      const q = url.searchParams.get('q') ?? '';
      const label = q.match(/label:"([^"]+)"/)?.[1];
      const words = q
        .replace(/repo:\S+|is:\S+|assignee:\S+|label:"[^"]+"/g, '')
        .trim()
        .toLowerCase();
      const items = g.issues
        .filter((i) => i.state === 'open')
        .filter((i) => !q.includes('assignee:@me') || i.assignee === 'ada')
        .filter((i) => !label || i.labels.includes(label))
        .filter((i) => !words || i.title.toLowerCase().includes(words))
        .map(ghIssue);
      return send(200, { items });
    }
    m = p.match(/^\/github\/repos\/acme\/demo\/issues\/(\d+)(\/labels(?:\/(.+))?|\/comments)?$/);
    if (m) {
      const issue = g.issues.find((i) => i.number === Number(m[1]));
      if (!issue) return send(404, { message: 'Not Found' });
      if (m[2] === '/comments') return send(201, { id: db.writes.length });
      if (m[2]?.startsWith('/labels')) {
        if (method === 'DELETE') issue.labels = issue.labels.filter((l) => l !== decodeURIComponent(m[3]));
        else issue.labels = [...new Set([...issue.labels, ...(json()?.labels ?? [])])];
        return send(
          200,
          issue.labels.map((name) => ({ name })),
        );
      }
      if (method === 'PATCH') issue.state = json()?.state ?? issue.state;
      return send(200, ghIssue(issue));
    }
    send(404, { message: `Not Found: ${method} ${p}` });
  }

  return new Promise((resolve) =>
    server.listen(port, '127.0.0.1', () => {
      const url = `http://127.0.0.1:${server.address().port}`;
      resolve({ url, close: () => new Promise((r) => server.close(r)) });
    }),
  );
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const i = process.argv.indexOf('--port');
  const port = Number(i > 0 ? process.argv[i + 1] : process.env.PORT || 4101);
  startFakeTrackers(port).then(({ url }) => {
    console.log(`fake Jira, Trello, GitHub, ClickUp, GitLab and Azure DevOps on ${url}`);
    console.log(
      `  Jira : site ${url} · Trello : ESCOUADE_TRELLO_API=${url}/1 · GitHub : ESCOUADE_GITHUB_API=${url}/github · ClickUp : ESCOUADE_CLICKUP_API=${url}/clickup/api/v2 · GitLab : hébergeur GitLab à ${url} · Azure DevOps : ESCOUADE_AZURE_DEVOPS_API=${url}/azure · Bitbucket : ESCOUADE_BITBUCKET_API=${url}/bitbucket/2.0`,
    );
  });
}
