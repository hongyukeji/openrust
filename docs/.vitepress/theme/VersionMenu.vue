<script setup>
import { onMounted, ref } from "vue";
import { useData, withBase } from "vitepress";

const { lang } = useData();
const labels = { en: "Documentation version", "zh-Hans": "文档版本", "zh-Hant": "文件版本" };
const versions = ref([]);
const current = ref("");
let root;
let site;

onMounted(async () => {
    site = new URL(withBase("/"), location.href);
    const data = await (await fetch(new URL("docs-site.json", site))).json();
    root = data.version ? new URL("../", site) : site;
    versions.value = data.versions;
    const preview = import.meta.env.DEV && new URL(location.href).searchParams.get("version");
    current.value = data.version ?? (data.versions.includes(preview) ? preview : data.versions[0]);
});

function switchVersion(event) {
    const url = new URL(location.href);
    const version = event.target.value;
    if (import.meta.env.DEV) url.searchParams.set("version", version);
    else {
        const prefix = version === versions.value[0] ? "" : `${version}/`;
        url.pathname = root.pathname + prefix + url.pathname.slice(site.pathname.length);
    }
    location.assign(url);
}
</script>

<template>
    <select v-if="versions.length" :aria-label="labels[lang]" :value="current" @change="switchVersion">
        <option v-for="version in versions" :key="version" :value="version">{{ version }}</option>
    </select>
</template>

<style scoped>
select {
    appearance: auto;
    background: var(--vp-c-bg);
    color: var(--vp-c-text-1);
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
    margin-inline: 8px;
}
</style>
