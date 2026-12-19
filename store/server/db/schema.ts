import { sql } from 'drizzle-orm';
import {
  bigint,
  bigserial,
  date,
  boolean,
  index,
  integer,
  jsonb,
  pgTable,
  primaryKey,
  serial,
  text,
  timestamp,
  uniqueIndex,
} from 'drizzle-orm/pg-core';
import type { Docs } from '../utils/readme';

// The store's tables. A migration only adds (tables, columns, indexes): a new container can fail after it and leave
// the old one online, still reading the old names (docs/STORE.md, §1.3).

const at = (name: string) => timestamp(name, { withTimezone: true });

/** What the service notes about itself: the last beat of the queue (`queue.beat`), read by /api/health. */
export const serviceState = pgTable('service_state', {
  key: text('key').primaryKey(),
  at: at('at').notNull().defaultNow(),
});

/**
 * An author's account: their GitHub identity (the numeric id, which does not change; the login, name and avatar are
 * read again at each sign-in), and the e-mail they gave for the notices, once its link is followed (docs/STORE.md, §2.3).
 */
export const accounts = pgTable('accounts', {
  id: serial('id').primaryKey(),
  provider: text('provider').notNull().default('github'),
  githubId: bigint('github_id', { mode: 'number' }).notNull().unique(),
  login: text('login').notNull(),
  name: text('name'),
  avatarUrl: text('avatar_url'),
  email: text('email'),
  emailVerifiedAt: at('email_verified_at'),
  createdAt: at('created_at').notNull().defaultNow(),
  seenAt: at('seen_at').notNull().defaultNow(),
});

/**
 * A session: the hash of its random token (the cookie holds the token, the base never does), 30 days. The user's
 * GitHub token, sealed (AES-256-GCM), reads their installations of the App; it goes at sign-out, and after 8 h at most.
 */
export const sessions = pgTable(
  'sessions',
  {
    id: text('id').primaryKey(),
    accountId: integer('account_id')
      .notNull()
      .references(() => accounts.id, { onDelete: 'cascade' }),
    createdAt: at('created_at').notNull().defaultNow(),
    expiresAt: at('expires_at').notNull(),
    githubToken: text('github_token'),
    githubTokenExpiresAt: at('github_token_expires_at'),
  },
  (t) => [index('sessions_account').on(t.accountId)],
);

/** The link sent to check an e-mail address: the hash of its token, the address it vouches for, 24 hours. */
export const emailTokens = pgTable(
  'email_tokens',
  {
    id: text('id').primaryKey(),
    accountId: integer('account_id')
      .notNull()
      .references(() => accounts.id, { onDelete: 'cascade' }),
    email: text('email').notNull(),
    createdAt: at('created_at').notNull().defaultNow(),
    expiresAt: at('expires_at').notNull(),
  },
  (t) => [index('email_tokens_account').on(t.accountId)],
);

/** An installation of the GitHub App: on a user or an organization, as its webhooks tell it. */
export const installations = pgTable('installations', {
  id: bigint('id', { mode: 'number' }).primaryKey(),
  ownerId: bigint('owner_id', { mode: 'number' }).notNull(),
  ownerLogin: text('owner_login').notNull(),
  ownerType: text('owner_type').notNull(),
  repositorySelection: text('repository_selection').notNull().default('selected'),
  suspendedAt: at('suspended_at'),
  createdAt: at('created_at').notNull().defaultNow(),
  updatedAt: at('updated_at').notNull().defaultNow(),
});

/** The repositories an installation reaches (all of an owner's, or the chosen ones). */
export const installationRepos = pgTable(
  'installation_repos',
  {
    installationId: bigint('installation_id', { mode: 'number' })
      .notNull()
      .references(() => installations.id, { onDelete: 'cascade' }),
    repoId: bigint('repo_id', { mode: 'number' }).notNull(),
    fullName: text('full_name').notNull(),
    private: boolean('private').notNull().default(false),
  },
  (t) => [primaryKey({ columns: [t.installationId, t.repoId] })],
);

/**
 * Which installations an account reaches: those GitHub lists for them at sign-in. GitHub lists an installation to
 * anyone with an explicit access to one of its repositories, reading included: it gives no right by itself.
 */
export const accountInstallations = pgTable(
  'account_installations',
  {
    accountId: integer('account_id')
      .notNull()
      .references(() => accounts.id, { onDelete: 'cascade' }),
    installationId: bigint('installation_id', { mode: 'number' })
      .notNull()
      .references(() => installations.id, { onDelete: 'cascade' }),
  },
  (t) => [primaryKey({ columns: [t.accountId, t.installationId] })],
);

/**
 * What each account sees of an installation (ESC-952), kept apart from the installation's own list: the repositories
 * GitHub listed for this account, and whether it administers each (`admin`, null until GitHub said it), as GitHub
 * last said it (`checkedAt`). A submission, a publication and a take-over ask GitHub again whatever it holds; a token
 * refreshed asks again what has grown old (server/utils/access.ts).
 */
export const accountRepos = pgTable(
  'account_repos',
  {
    accountId: integer('account_id')
      .notNull()
      .references(() => accounts.id, { onDelete: 'cascade' }),
    installationId: bigint('installation_id', { mode: 'number' })
      .notNull()
      .references(() => installations.id, { onDelete: 'cascade' }),
    repoId: bigint('repo_id', { mode: 'number' }).notNull(),
    admin: boolean('admin'),
    checkedAt: at('checked_at'),
  },
  (t) => [primaryKey({ columns: [t.accountId, t.installationId, t.repoId] }), index('account_repos_repo').on(t.repoId)],
);

/** The webhooks received, by GitHub's delivery id: a delivery replayed is not handled twice. 30 days. */
export const webhookDeliveries = pgTable('webhook_deliveries', {
  id: text('id').primaryKey(),
  event: text('event').notNull(),
  action: text('action'),
  receivedAt: at('received_at').notNull().defaultNow(),
});

/**
 * The journal of actions (who signed in, gave an address, exported, deleted; what GitHub said of the App's
 * installations), for security and disputes: one year (docs/STORE.md, §2.3). The account's row may go before its
 * entries: they keep the GitHub id of whoever acted.
 */
export const audit = pgTable(
  'audit',
  {
    id: bigserial('id', { mode: 'number' }).primaryKey(),
    at: at('at').notNull().defaultNow(),
    accountId: integer('account_id').references(() => accounts.id, { onDelete: 'set null' }),
    githubId: bigint('github_id', { mode: 'number' }),
    action: text('action').notNull(),
    detail: jsonb('detail').$type<Record<string, unknown>>(),
  },
  (t) => [index('audit_account').on(t.accountId), index('audit_at').on(t.at)],
);

/**
 * A plugin of the store: its id (the manifest's, reserved to its account even once removed), the repository it is
 * published from and the installation of the App that reads it, what the author chose at the first publication
 * (categories, keywords), and whether a new tag may be published without their click (docs/STORE.md, §3.5).
 * What its author did of it since (docs/STORE.md, §2.2): taken off the list (`unlistedAt`); deleted (`deletedAt`,
 * its page and archives go 30 days later, `purgedAt`, the numbers it used kept in `retiredVersions`); offered to
 * another account (`transferTo`, until they accept); transferred (`transferredAt`, from `transferredFrom`, the
 * publications frozen until `frozenUntil`); its repository moved to another owner on GitHub (`repoMovedAt`).
 */
export const plugins = pgTable(
  'plugins',
  {
    id: text('id').primaryKey(),
    accountId: integer('account_id').references(() => accounts.id, { onDelete: 'set null' }),
    repoId: bigint('repo_id', { mode: 'number' }).notNull(),
    repoFullName: text('repo_full_name').notNull(),
    /** Its folder in the repository, '' at the root (ESC-313): a plugin is (repository, folder), set at its first publication. */
    path: text('path').notNull().default(''),
    installationId: bigint('installation_id', { mode: 'number' }),
    categories: jsonb('categories').$type<string[]>().notNull().default([]),
    keywords: jsonb('keywords').$type<string[]>().notNull().default([]),
    autoPublish: boolean('auto_publish').notNull().default(false),
    createdAt: at('created_at').notNull().defaultNow(),
    unlistedAt: at('unlisted_at'),
    deletedAt: at('deleted_at'),
    purgedAt: at('purged_at'),
    retiredVersions: jsonb('retired_versions').$type<string[]>().notNull().default([]),
    transferTo: integer('transfer_to').references(() => accounts.id, { onDelete: 'set null' }),
    transferAskedAt: at('transfer_asked_at'),
    transferredAt: at('transferred_at'),
    transferredFrom: text('transferred_from'),
    frozenUntil: at('frozen_until'),
    repoMovedAt: at('repo_moved_at'),
    /**
     * Its source changed by its author (ESC-313): another repository or folder of theirs, from its next version on
     * (which goes to the review); `sourceFrom` names the one before (`owner/name` or `owner/name/folder`).
     */
    sourceChangedAt: at('source_changed_at'),
    sourceFrom: text('source_from'),
  },
  (t) => [index('plugins_account').on(t.accountId), index('plugins_repo').on(t.repoId)],
);

/**
 * A version as submitted (by its author, or by a new tag's webhook) and frozen (docs/STORE.md, §3.4): the tag resolved
 * once into its commit, the archive kept as GitHub sent it and its SHA-256, the release's binaries, the ten checks and
 * their verdict; once they pass, `version.json` and its SHA-256, the version's fingerprint, and its README and docs
 * rendered and cut down for its page (`docs`, server/utils/readme.ts). `state`: `checking`,
 * `error` (the store failed, the checks may run again), `rejected`, `held` (a person must look: a name too close),
 * `ready` (waits for the author's click), `published`, `dismissed` (a version waiting that its author set aside). A
 * published version never changes; its number is not used again; its author may take it back (`yankedAt`): it is no
 * longer offered, those who have it keep it. A tag moved on the repository afterwards is noted, nothing else changes.
 */
export const versions = pgTable(
  'versions',
  {
    id: serial('id').primaryKey(),
    pluginId: text('plugin_id'),
    accountId: integer('account_id').references(() => accounts.id, { onDelete: 'set null' }),
    origin: text('origin').notNull().default('author'),
    installationId: bigint('installation_id', { mode: 'number' }).notNull(),
    repoId: bigint('repo_id', { mode: 'number' }).notNull(),
    repoFullName: text('repo_full_name').notNull(),
    /** The folder of the repository it was read from, '' at the root (ESC-313). */
    path: text('path').notNull().default(''),
    tag: text('tag').notNull(),
    commit: text('commit').notNull(),
    tagDate: at('tag_date'),
    version: text('version'),
    state: text('state').notNull().default('checking'),
    step: text('step'),
    error: text('error'),
    checks: jsonb('checks').$type<unknown[]>().notNull().default([]),
    manifest: jsonb('manifest').$type<Record<string, unknown>>(),
    manifestSha256: text('manifest_sha256'),
    archiveSha256: text('archive_sha256'),
    archiveSize: integer('archive_size'),
    binaries: jsonb('binaries').$type<Record<string, unknown>>(),
    screenshots: jsonb('screenshots').$type<{ path: string; sha256: string; format: string; width: number; height: number }[]>(),
    /** Its icon re-encoded at 256 and 64 px, by their SHA-256 (PLG-13); null without one. */
    icon: jsonb('icon').$type<{ '256': string; '64': string }>(),
    versionJson: text('version_json'),
    versionSha256: text('version_sha256'),
    review: boolean('review').notNull().default(true),
    docs: jsonb('docs').$type<Docs>(),
    createdAt: at('created_at').notNull().defaultNow(),
    checkedAt: at('checked_at'),
    publishedAt: at('published_at'),
    tagMovedAt: at('tag_moved_at'),
    tagMovedTo: text('tag_moved_to'),
    yankedAt: at('yanked_at'),
    /** The review's answer (STORE-8): `changes` asked, `refused`, or `verified` once a signature is taken in. */
    reviewState: text('review_state'),
    /** What the review said to the author (changes asked, refused), sent by e-mail too. */
    reviewMessage: text('review_message'),
    reviewedAt: at('reviewed_at'),
    /** The report the review's script sent (markdown, for the administrator alone: it may quote the plugin's code). */
    reviewReport: text('review_report'),
    /** The verdict the report proposed: `Vérifier`, `Demander des changements`, `Refuser`, or null to decide. */
    reviewVerdict: text('review_verdict'),
    reviewReportAt: at('review_report_at'),
  },
  (t) => [
    index('versions_plugin').on(t.pluginId),
    index('versions_account').on(t.accountId),
    index('versions_repo_tag').on(t.repoId, t.tag),
    uniqueIndex('versions_published')
      .on(t.pluginId, t.version)
      .where(sql`${t.state} = 'published'`),
  ],
);

/**
 * The installations counted, by plugin, version, day and event (`install` or `update`): a counter and nothing else.
 * The app sends one only if its user accepted the statistics, without any id; the store keeps no address, no time
 * finer than the day (docs/STORE.md, §5.4).
 */
export const installsDaily = pgTable(
  'installs_daily',
  {
    pluginId: text('plugin_id').notNull(),
    version: text('version').notNull(),
    day: date('day', { mode: 'string' }).notNull(),
    event: text('event').notNull(),
    count: integer('count').notNull().default(0),
  },
  (t) => [primaryKey({ columns: [t.pluginId, t.version, t.day, t.event] })],
);

/**
 * The revocation lists, as the user signed them on their machine (docs/STORE.md, §4.6): the file's bytes and its
 * `.minisig`, checked with the public keys before they are taken in; the serial only goes up. The last one is served.
 */
export const revocationLists = pgTable('revocation_lists', {
  serial: integer('serial').primaryKey(),
  json: text('json').notNull(),
  minisig: text('minisig').notNull(),
  issuedAt: at('issued_at').notNull(),
  receivedAt: at('received_at').notNull().defaultNow(),
});

/**
 * A report of a plugin (« Signaler », docs/STORE.md §4.6): open to anyone, with an e-mail address to answer to and no
 * GitHub account (the DSA's notice and action, decided on 2026-10-29). It goes to the review queue (STORE-8); the
 * author sees that one is open, never who sent it. `state`: `open`, then what the review decides.
 */
export const reports = pgTable(
  'reports',
  {
    id: serial('id').primaryKey(),
    pluginId: text('plugin_id').notNull(),
    version: text('version'),
    reason: text('reason').notNull(),
    details: text('details').notNull(),
    email: text('email').notNull(),
    lang: text('lang').notNull().default('fr'),
    state: text('state').notNull().default('open'),
    createdAt: at('created_at').notNull().defaultNow(),
    /** When the review closed it (`state`: `dismissed` or `upheld`), and what it answered its sender. */
    closedAt: at('closed_at'),
    answer: text('answer'),
  },
  (t) => [index('reports_plugin').on(t.pluginId), index('reports_state').on(t.state)],
);

/**
 * The signatures of the review (docs/STORE.md, §4.5): made on the user's machine with the store's key, over a
 * version's `version.json`, and checked with the public keys before they are taken in. Kept apart from `versions`
 * (no foreign key): a plugin's purge does not take them, and an app that has the version keeps its seal's proof.
 * `summary` is the public summary of the review, in both languages.
 */
export const signatures = pgTable(
  'signatures',
  {
    pluginId: text('plugin_id').notNull(),
    version: text('version').notNull(),
    versionSha256: text('version_sha256').notNull(),
    minisig: text('minisig').notNull(),
    keyId: text('key_id').notNull(),
    signedAt: at('signed_at').notNull(),
    receivedAt: at('received_at').notNull().defaultNow(),
    summary: jsonb('summary').$type<{ fr: string; en: string }>(),
  },
  (t) => [primaryKey({ columns: [t.pluginId, t.version] })],
);

/**
 * The administration tokens (docs/STORE.md, §4.1): an administrator makes one in their account for the review's
 * script; it reads the queue, sends a report, a signature or a revocation list, and nothing else. The base keeps its
 * hash alone; it is shown once, when it is made. It acts only while its account is still in STORE_ADMINS.
 */
export const adminTokens = pgTable(
  'admin_tokens',
  {
    id: text('id').primaryKey(),
    accountId: integer('account_id')
      .notNull()
      .references(() => accounts.id, { onDelete: 'cascade' }),
    label: text('label').notNull(),
    /** Its first characters, to tell it apart in the list (never enough to use it). */
    hint: text('hint').notNull(),
    createdAt: at('created_at').notNull().defaultNow(),
    usedAt: at('used_at'),
    revokedAt: at('revoked_at'),
  },
  (t) => [index('admin_tokens_account').on(t.accountId)],
);

/**
 * The public announcements on Discord of an author's new plugins and versions, by public channel and by UTC day
 * (docs/STORE.md, §4.7): past the limit, the messages are not sent and their lines kept in `skipped`, for the one
 * message that sums them up at the end of the day. Nothing else of the author: their login is public on the store.
 */
export const discordQuota = pgTable(
  'discord_quota',
  {
    channel: text('channel').notNull(),
    login: text('login').notNull(),
    day: date('day', { mode: 'string' }).notNull(),
    sent: integer('sent').notNull().default(0),
    skipped: jsonb('skipped').$type<string[]>().notNull().default([]),
  },
  (t) => [primaryKey({ columns: [t.channel, t.login, t.day] })],
);

// ---- The store's MCP server and its OAuth (ESC-317, docs/STORE.md §2.5) ----

/**
 * A client of the MCP server, registered by itself (RFC 7591): public (no secret, PKCE instead), its name as it gave it
 * (shown on the consent page as the client's own words), the addresses it may be sent back to.
 */
export const oauthClients = pgTable('oauth_clients', {
  id: text('id').primaryKey(),
  name: text('name').notNull(),
  uri: text('uri'),
  redirectUris: jsonb('redirect_uris').$type<string[]>().notNull(),
  createdAt: at('created_at').notNull().defaultNow(),
});

/**
 * An authorization asked by a client (`/oauth/authorize`), the time of the sign-in and the consent: ten minutes. The
 * hash of its id only (the consent page's address holds it); its PKCE challenge (S256), the scopes and the resource.
 */
export const oauthRequests = pgTable('oauth_requests', {
  id: text('id').primaryKey(),
  clientId: text('client_id')
    .notNull()
    .references(() => oauthClients.id, { onDelete: 'cascade' }),
  redirectUri: text('redirect_uri').notNull(),
  state: text('state'),
  codeChallenge: text('code_challenge').notNull(),
  scopes: jsonb('scopes').$type<string[]>().notNull(),
  resource: text('resource').notNull(),
  createdAt: at('created_at').notNull().defaultNow(),
  expiresAt: at('expires_at').notNull(),
});

/**
 * What an author let a client do (« Applications connectées »): one row per consent, its scopes, the resource its
 * tokens are good for, its last use; revoked by the author, or gone with the account.
 */
export const oauthGrants = pgTable(
  'oauth_grants',
  {
    id: serial('id').primaryKey(),
    accountId: integer('account_id')
      .notNull()
      .references(() => accounts.id, { onDelete: 'cascade' }),
    clientId: text('client_id')
      .notNull()
      .references(() => oauthClients.id, { onDelete: 'cascade' }),
    scopes: jsonb('scopes').$type<string[]>().notNull(),
    resource: text('resource').notNull(),
    createdAt: at('created_at').notNull().defaultNow(),
    usedAt: at('used_at'),
    revokedAt: at('revoked_at'),
  },
  (t) => [index('oauth_grants_account').on(t.accountId)],
);

/**
 * The codes and tokens of a grant, by the hash of each (never the token): an authorization code (10 minutes, once, with
 * its PKCE challenge and its address), an access token (1 hour), a refresh token (30 days, swapped at each use: one used
 * twice revokes its grant).
 */
export const oauthTokens = pgTable(
  'oauth_tokens',
  {
    id: text('id').primaryKey(),
    grantId: integer('grant_id')
      .notNull()
      .references(() => oauthGrants.id, { onDelete: 'cascade' }),
    kind: text('kind').$type<'code' | 'access' | 'refresh'>().notNull(),
    codeChallenge: text('code_challenge'),
    redirectUri: text('redirect_uri'),
    createdAt: at('created_at').notNull().defaultNow(),
    expiresAt: at('expires_at').notNull(),
    usedAt: at('used_at'),
  },
  (t) => [index('oauth_tokens_grant').on(t.grantId)],
);
