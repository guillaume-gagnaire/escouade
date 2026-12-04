<script setup lang="ts">
import { AVATAR_SIZE, CONTRIBUTORS, avatarOf, issueOf, profileOf, pullOf } from '~/data/contributors';
import { REPO } from '~/data/site';

// The people who helped Escouade: a card each (photo, name, GitHub profile, what they brought and its numbers),
// then a quiet call to do the same. The photos are the site's own files: no visitor's request goes to GitHub.
const { lang, text } = useLang();
const asset = useAsset();
const t = computed(() => text.value.contributors);

usePageHead('contributors', { title: `${t.value.title} · Escouade`, description: t.value.lede });
</script>

<template>
  <SiteHeader page />
  <main class="page">
    <div class="wrap">
      <h1>{{ t.title }}</h1>
      <p class="lede">{{ t.lede }}</p>

      <ul class="cards">
        <li v-for="c in CONTRIBUTORS" :id="c.login.toLowerCase()" :key="c.login" class="card">
          <div class="who">
            <img
              class="photo"
              :src="asset(avatarOf(c.login))"
              :width="AVATAR_SIZE / 2"
              :height="AVATAR_SIZE / 2"
              :alt="c.name"
              loading="lazy"
              decoding="async"
            />
            <div class="names">
              <h2 class="name">{{ c.name }}</h2>
              <a class="login" :href="profileOf(c.login)">@{{ c.login }}</a>
            </div>
          </div>
          <p class="text">{{ c.text[lang] }}</p>
          <dl class="refs">
            <div v-if="c.pulls.length" class="ref">
              <dt>{{ t.pulls }}</dt>
              <dd>
                <a v-for="n in c.pulls" :key="n" :href="pullOf(n)">#{{ n }}</a>
              </dd>
            </div>
            <div v-if="c.issues.length" class="ref">
              <dt>{{ t.issues }}</dt>
              <dd>
                <a v-for="n in c.issues" :key="n" :href="issueOf(n)">#{{ n }}</a>
              </dd>
            </div>
          </dl>
        </li>
      </ul>

      <section class="join" aria-labelledby="join">
        <h2 id="join">{{ t.join.title }}</h2>
        <p>{{ t.join.text }}</p>
        <p class="links">
          <a class="arrow" :href="REPO">{{ t.join.repo }}</a>
          <a class="arrow" :href="`${REPO}/issues`">{{ t.join.issues }}</a>
        </p>
      </section>
    </div>
  </main>
  <SiteFooter />
</template>

<style scoped>
.page {
  padding: 72px 0 112px;
}
h1 {
  font-size: clamp(32px, 3.4vw, 42px);
  font-weight: 600;
  line-height: 1.12;
  letter-spacing: -0.032em;
}
.lede {
  max-width: 680px;
  margin-top: 16px;
  color: var(--muted);
  font-size: 18.5px;
  line-height: 1.6;
  text-wrap: pretty;
}
.cards {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr));
  gap: 16px;
  margin: 48px 0 0;
  padding: 0;
  list-style: none;
}
.card {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
  padding: 24px;
  border: 1px solid var(--line);
  border-radius: 16px;
  background: var(--surface);
  scroll-margin-top: 96px;
}
.card:target {
  border-color: color-mix(in srgb, var(--brand) 55%, transparent);
}
.who {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
}
.photo {
  flex: none;
  width: 48px;
  height: 48px;
  border-radius: 50%;
  background: var(--surface-2);
  box-shadow: 0 0 0 1px var(--line-strong);
}
.names {
  min-width: 0;
}
.name {
  font-size: 16.5px;
  font-weight: 600;
  line-height: 1.3;
  letter-spacing: -0.015em;
  overflow-wrap: anywhere;
}
.login {
  color: var(--muted);
  font-size: 14px;
  overflow-wrap: anywhere;
  transition: color 0.2s var(--ease);
}
.login:hover {
  color: var(--brand-hi);
}
.text {
  color: var(--muted);
  font-size: 15.5px;
  line-height: 1.55;
  text-wrap: pretty;
}
.refs {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: auto 0 0;
  padding-top: 14px;
  border-top: 1px solid var(--line);
  font-size: 13.5px;
}
.ref {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 12px;
}
dt {
  color: var(--dim);
}
dd {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 10px;
  margin: 0;
}
dd a {
  color: var(--text);
  font-family: 'JetBrains Mono', ui-monospace, monospace;
  font-size: 12.5px;
  transition: color 0.2s var(--ease);
}
dd a:hover {
  color: var(--brand-hi);
}
.join {
  max-width: 680px;
  margin-top: 72px;
  padding-top: 28px;
  border-top: 1px solid var(--line);
}
.join h2 {
  font-size: 18px;
  font-weight: 600;
  letter-spacing: -0.015em;
}
.join p {
  margin-top: 8px;
  color: var(--muted);
  font-size: 15.5px;
}
.join .links {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 24px;
  margin-top: 16px;
  font-size: 15px;
}
</style>
