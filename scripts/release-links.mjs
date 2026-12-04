#!/usr/bin/env node
// tauri-action 1.0 writes into latest.json the API address of each file,
// `https://api.github.com/repos/<owner>/<repo>/releases/assets/<id>`, where 0.x wrote its browser download link. The updater and
// scripts/release-check.mjs want `https://github.com/<owner>/<repo>/releases/download/<tag>/<file>`: no rate limit of the API
// (60 an hour per address without a token, a company's proxy shares one), no `Accept` header to get right. This puts the download
// links back, in place:
//   node scripts/release-links.mjs <latest.json> <assets.json> <tag>
// assets.json is the draft's `GET /releases/<id>/assets`. A link already in download form is left as it is; a link by id that
// names no file of the draft is an error (exit 1), left as it is.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/** `{ repo, id }` of a `…/repos/<owner>/<repo>/releases/assets/<id>` link; null for any other. */
function apiAsset(url) {
  try {
    const parts = new URL(url).pathname.split('/');
    const at = parts.indexOf('repos');
    const [owner, repo, releases, assets, id] = parts.slice(at + 1);
    return at >= 0 && owner && repo && releases === 'releases' && assets === 'assets' && /^\d+$/.test(id) && parts.length === at + 6
      ? { repo: `${owner}/${repo}`, id: Number(id) }
      : null;
  } catch {
    return null;
  }
}

/** `latest` with the links by asset id put to `…/releases/download/<tag>/<file>`, and what could not be: `{ latest, problems }`. */
export function relink(latest, assets, tag) {
  const found = [];
  const files = Array.isArray(assets) ? assets : [];
  const platforms = {};
  for (const [name, entry] of Object.entries(latest?.platforms && typeof latest.platforms === 'object' ? latest.platforms : {})) {
    const api = apiAsset(entry?.url);
    if (!api) {
      platforms[name] = entry;
      continue;
    }
    const asset = files.find((a) => a?.id === api.id);
    if (!asset?.name) {
      found.push(`${name}: the link "${entry.url}" names no file of the release`);
      platforms[name] = entry;
      continue;
    }
    platforms[name] = {
      ...entry,
      url: `https://github.com/${api.repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(asset.name)}`,
    };
  }
  return { latest: { ...latest, platforms }, problems: found };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const oneLine = (text) => String(text).replace(/\s*\r?\n\s*/g, ' ');
  const fail = (message) => {
    console.log(`::error::${oneLine(message)}`);
    process.exitCode = 1;
  };
  const [latestFile, assetsFile, tag] = process.argv.slice(2);
  if (!latestFile || !assetsFile || !tag) {
    fail('usage: node scripts/release-links.mjs <latest.json> <assets.json> <tag>');
  } else {
    let latest;
    let assets;
    try {
      latest = JSON.parse(fs.readFileSync(latestFile, 'utf8'));
      assets = JSON.parse(fs.readFileSync(assetsFile, 'utf8'));
    } catch (error) {
      fail(`cannot read ${latestFile} and ${assetsFile}: ${error.message}`);
    }
    if (latest !== undefined) {
      const result = relink(latest, assets, tag);
      for (const problem of result.problems) fail(problem);
      fs.writeFileSync(latestFile, JSON.stringify(result.latest, null, 2));
    }
  }
}
