<script setup lang="ts">
import { fmt } from '~/data/catalog';
import { CONTRIBUTORS, avatarOf, contributorsPath } from '~/data/contributors';

// At the bottom of the home page, in its last section: the photos of the people who helped, each leading to their card on the page of the
// contributors. The photos are the site's own files.
const { lang, text } = useLang();
const asset = useAsset();
const page = computed(() => contributorsPath(lang.value));
</script>

<template>
  <section class="row" aria-labelledby="contributors-row">
    <div class="inner">
      <h2 id="contributors-row" class="label">{{ fmt(text.contributors.home.title, { count: CONTRIBUTORS.length }) }}</h2>
      <ul class="photos">
        <li v-for="c in CONTRIBUTORS" :key="c.login">
          <NuxtLink :to="`${page}#${c.login.toLowerCase()}`" :title="c.name">
            <img :src="asset(avatarOf(c.login))" width="40" height="40" :alt="c.name" loading="lazy" decoding="async" />
          </NuxtLink>
        </li>
      </ul>
      <NuxtLink class="arrow all" :to="page">{{ text.contributors.home.all }}</NuxtLink>
    </div>
  </section>
</template>

<style scoped>
.row {
  margin-top: clamp(64px, 8vw, 96px);
}
.inner {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 20px;
  text-align: center;
}
.label {
  color: var(--muted);
  font-size: 14.5px;
  font-weight: 500;
  letter-spacing: 0;
}
.photos {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}
.photos a {
  display: block;
  border-radius: 50%;
}
.photos img {
  width: 40px;
  height: 40px;
  border-radius: 50%;
  background: var(--surface-2);
  box-shadow: 0 0 0 1px var(--line-strong);
  transition: transform 0.2s var(--ease);
}
.photos a:hover img {
  transform: translateY(-2px);
}
.photos a:focus-visible {
  outline-offset: 2px;
  border-radius: 50%;
}
.all {
  font-size: 14.5px;
}
</style>
