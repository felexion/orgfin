<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- Draws a ```mermaid block in the site's own colors, in the reader's browser.
     GitHub draws the same block by itself, so the text stays plain Markdown. -->
<script setup lang="ts">
import { useData } from "vitepress";
import { onMounted, ref, useId, useTemplateRef, watch } from "vue";

const props = defineProps<{ code: string }>();
const { isDark } = useData();
const id = `diagram-${useId().replace(/\W/g, "")}`;
const source = decodeURIComponent(props.code);
const svg = ref("");
const problem = ref("");
const large = useTemplateRef<HTMLDialogElement>("large");

async function draw() {
  const { default: mermaid } = await import("mermaid");
  // The page's fonts must be there first, or the boxes are measured wrong.
  await document.fonts.ready;
  const color = (name: string) =>
    getComputedStyle(document.documentElement).getPropertyValue(`--vp-c-${name}`).trim();
  const [text, line, box, group, page] = ["text-1", "text-3", "bg", "bg-soft", "bg"].map(color);
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: "strict",
    theme: "base",
    themeVariables: {
      darkMode: isDark.value,
      fontFamily: "Geist, Segoe UI, sans-serif",
      fontSize: "15px",
      background: page,
      primaryColor: box,
      primaryTextColor: text,
      primaryBorderColor: text,
      secondaryColor: group,
      tertiaryColor: group,
      lineColor: line,
      textColor: text,
      mainBkg: box,
      clusterBkg: group,
      clusterBorder: line,
      edgeLabelBackground: page,
      attributeBackgroundColorOdd: box,
      attributeBackgroundColorEven: group,
      noteBkgColor: group,
      noteTextColor: text,
      noteBorderColor: line,
    },
  });
  try {
    svg.value = (await mermaid.render(id, source)).svg;
    problem.value = "";
  } catch (e) {
    problem.value = `This diagram could not be drawn. ${e}`;
  }
}

onMounted(draw);
watch(isDark, draw, { flush: "post" });
</script>

<template>
  <figure class="diagram">
    <pre v-if="problem">{{ problem }}</pre>
    <template v-else>
      <div class="drawing" v-html="svg" />
      <button v-if="svg" type="button" @click="large?.showModal()">Enlarge</button>
      <dialog ref="large" aria-label="Enlarged diagram" @click.self="large?.close()">
        <form method="dialog"><button>Close</button></form>
        <div class="scroll" v-html="svg" />
      </dialog>
    </template>
  </figure>
</template>

<style scoped>
.diagram {
  margin: 20px 0;
  padding: 16px;
  border: 1px solid var(--vp-c-divider);
}
.drawing {
  min-height: 80px;
  text-align: center;
}
.diagram button {
  margin-top: 12px;
  padding: 2px 12px;
  border: 1px solid var(--vp-c-divider);
  font-size: 13px;
}
.diagram button:hover {
  border-color: var(--vp-c-text-1);
}
dialog {
  width: 96vw;
  max-width: none;
  height: 94vh;
  max-height: none;
  margin: auto;
  padding: 0 16px 16px;
  border: 1px solid var(--vp-c-text-1);
  background: var(--vp-c-bg);
  color: var(--vp-c-text-1);
}
dialog[open] {
  display: flex;
  flex-direction: column;
}
.scroll {
  flex: 1;
  margin-top: 12px;
  overflow: auto;
}
/* Its real size, so small text can be read. */
.scroll :deep(svg) {
  display: block;
  width: max-content;
  min-width: 100%;
  max-width: none !important;
}
</style>
