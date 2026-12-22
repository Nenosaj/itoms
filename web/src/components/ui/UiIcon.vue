<script setup lang="ts">
const paths = {
  dashboard: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  workspace: "M3 7h18v13H3zM8 7V4h8v3m-13 5h18m-11 0v2h4v-2",
  overview: "M3 12h4l3-7 4 14 3-7h4",
  calendar: "M4 6h16v15H4zM8 3v6m8-6v6M4 11h16m-12 4h2m4 0h2",
  tickets: "M4 6h16v4a2 2 0 0 0 0 4v4H4v-4a2 2 0 0 0 0-4zM13 8v2m0 3v3",
  tasks: "M7 4H3v16h18V4h-9m-4 7 3 3 6-7",
  projects: "M3 7h6l2 2h10v11H3zm0 0V5h6l2 2h8v2",
  problems: "M12 3 2.8 20h18.4L12 3zm0 6v4m0 3h.01",
  changes: "M4 7h15m-4-4 4 4-4 4m5 6H5m4-4-4 4 4 4",
  findings: "M10.5 18a7.5 7.5 0 1 1 0-15 7.5 7.5 0 0 1 0 15zm6-2 4 4",
  risks: "M12 3 4 6v5c0 4.5 3 8 8 10 5-2 8-5.5 8-10V6l-8-3zm0 5v4m0 3h.01",
  maintenance:
    "m14 6 4 4m-6-5a5 5 0 0 0-5 6.5L3 16l5 5 4.5-4a5 5 0 0 0 6.5-5L15 8l4-4-3-1z",
  knowledge: "M3 5h6l3 2 3-2h6v14h-6l-3 2-3-2H3zm9 2v14",
  applications: "M4 4h6v6H4zm10 0h6v6h-6zM4 14h6v6H4zm10 0h6v6h-6z",
  reports: "M4 3v17h17M8 16v-4m5 4V8m5 8V5",
  activity: "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01",
  settings: "M4 7h16M4 17h16m-11-3v6m6-16v6",
  sidebar: "M3 5h18v14H3zm5 0v14",
  menu: "M4 6h16M4 12h16M4 18h16",
  close: "m6 6 12 12M18 6 6 18",
  logout: "M10 4H4v16h6m3-12 4 4-4 4m4-4H8",
  plus: "M12 5v14M5 12h14",
  download: "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4",
  chevron: "m9 5 7 7-7 7",
  back: "M20 12H4m7-7-7 7 7 7",
  filter: "M4 6h16l-6 7v5l-4 2v-7z",
  person:
    "M12 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zm-7 9v-2a5 5 0 0 1 5-5h4a5 5 0 0 1 5 5v2",
  clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zm0-14v5l3 2",
  edit: "m4 16-1 5 5-1L20 8l-4-4L4 16zm10-10 4 4",
  document: "M5 3h9l5 5v13H5zm9 0v5h5M8 12h8m-8 4h8",
  attachment: "m9 13 5-5a2.5 2.5 0 0 1 3.5 3.5l-8 8A4 4 0 1 1 4 14l8.5-8.5",
  inbox: "M4 6h16l2 8v5H2v-5zm-2 8h6l2 2h4l2-2h6",
  flag: "M5 21V4h13l-2 4 2 4H5",
  globe:
    "M3 12h18m-9-9a9 9 0 1 0 0 18 9 9 0 1 0 0-18zm0 0c-4 4-4 14 0 18m0-18c4 4 4 14 0 18",
  server: "M4 4h16v7H4zm0 9h16v7H4zm3-5h.01M7 17h.01m3-9h6m-6 9h6",
  monitor: "M3 4h18v13H3zm9 13v4m-4 0h8",
};

defineProps<{ name: keyof typeof paths }>();
</script>

<template>
  <svg
    aria-hidden="true"
    viewBox="0 0 24 24"
    class="size-4 shrink-0"
    fill="none"
    stroke="currentColor"
    stroke-width="1.65"
    stroke-linecap="round"
    stroke-linejoin="round"
  >
    <path :d="paths[name]" />
  </svg>
</template>
