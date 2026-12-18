#!/usr/bin/env node
// The branches of the origin that hold a tag's commit, among main and release/* (ESC-938). The Release builds and signs
// only a commit that went through one of them: a tag put on the commit of another branch, or of none, stops the run
// before anything is built.
//
//   node scripts/tag-branch.mjs <commit, or tag>
//
// Reads the remote-tracking branches of the checkout (origin/main, origin/release/*): the create job checks out with
// fetch-depth 0, which fetches them with their history. Exit 0 and the branches on stdout, or 1 and an error.
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

const ALLOWED = /^(main|release\/.+)$/;

/** The branches main and release/* of origin that hold `ref` (a commit or an annotated tag), sorted. */
export function tagBranches(ref, cwd = process.cwd()) {
  const git = (...args) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
  const commit = git('rev-parse', '--verify', `${ref}^{commit}`);
  const out = git('branch', '--remotes', '--contains', commit, '--format=%(refname)');
  return out
    .split('\n')
    .map((r) => r.trim().replace(/^refs\/remotes\/origin\//, ''))
    .filter((b) => b && !b.startsWith('refs/') && b !== 'HEAD' && ALLOWED.test(b))
    .sort();
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const ref = process.argv[2];
  if (!ref) {
    console.error('usage: node scripts/tag-branch.mjs <commit or tag>');
    process.exit(2);
  }
  let branches;
  try {
    branches = tagBranches(ref);
  } catch (e) {
    console.error(`::error::${ref} is not a commit of this checkout (${String(e.message).split('\n')[0]})`);
    process.exit(1);
  }
  if (branches.length === 0) {
    console.error(`::error::${ref} is on no branch main or release/* of the repository: the Release builds only those`);
    process.exit(1);
  }
  console.log(branches.join('\n'));
}
