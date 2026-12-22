<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { formatDay } from "../calendar/dates";

export type TrendPoint = { date: string; outcomes: number; events: number };

const props = defineProps<{
  points: TrendPoint[];
  variant?: "bars" | "line";
}>();
const pointIndex = ref(0);
watch(
  () => props.points,
  () => {
    const lastRecorded = props.points.reduce(
      (last, point, index) =>
        point.events > 0 || point.outcomes > 0 ? index : last,
      -1,
    );
    pointIndex.value =
      lastRecorded >= 0 ? lastRecorded : Math.max(0, props.points.length - 1);
  },
  { immediate: true },
);
const point = computed(() => props.points[pointIndex.value]);
const maximum = computed(() =>
  Math.max(
    4,
    Math.ceil(
      Math.max(0, ...props.points.map((p) => Math.max(p.events, p.outcomes))) /
        4,
    ) * 4,
  ),
);
const levels = [4, 3, 2, 1, 0];
const x = (index: number) =>
  props.points.length < 2
    ? 330
    : 40 + (index * 570) / (props.points.length - 1);
const y = (value: number) => 161 - (value * 147) / maximum.value;
const pointsFor = (series: "events" | "outcomes") =>
  props.points.map((p, index) => `${x(index)},${y(p[series])}`).join(" ");
const barWidth = computed(() => Math.min(19, 210 / props.points.length));
const eventColor = "var(--color-action)";
const outcomeColor = "var(--color-chart-secondary)";

function inspectPoint(event: PointerEvent) {
  if (event.pointerType === "touch") return;
  const graph = (event.currentTarget as SVGSVGElement).getBoundingClientRect();
  const ratio = (((event.clientX - graph.left) / graph.width) * 640 - 40) / 570;
  pointIndex.value = Math.min(
    props.points.length - 1,
    Math.max(0, Math.round(ratio * (props.points.length - 1))),
  );
}
</script>

<template>
  <div v-if="point" class="p-3.5 sm:px-4">
    <div
      class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 text-xs"
    >
      <p class="text-muted flex flex-wrap gap-x-3 gap-y-1">
        <span class="inline-flex items-center gap-1.5"
          ><span aria-hidden="true" class="bg-action h-0.5 w-4" />Recorded
          events</span
        >
        <span class="inline-flex items-center gap-1.5"
          ><span
            aria-hidden="true"
            class="border-chart-secondary w-4 border-t-2 border-dashed"
          />Current outcomes</span
        >
      </p>
      <p class="tabular-nums">
        <strong>{{ point.date }}</strong> · {{ point.events }} events ·
        {{ point.outcomes }} outcomes
      </p>
    </div>
    <svg
      aria-hidden="true"
      viewBox="0 0 640 179"
      class="mt-2 block w-full"
      @pointermove="inspectPoint"
    >
      <g v-for="level in levels" :key="level">
        <line
          x1="40"
          x2="610"
          :y1="y((maximum * level) / 4)"
          :y2="y((maximum * level) / 4)"
          stroke="var(--color-line)"
        />
        <text
          x="33"
          :y="y((maximum * level) / 4) + 4"
          text-anchor="end"
          fill="var(--color-muted)"
          font-size="12"
        >
          {{ (maximum * level) / 4 }}
        </text>
      </g>
      <line
        :x1="x(pointIndex)"
        :x2="x(pointIndex)"
        y1="14"
        y2="161"
        stroke="var(--color-control-line)"
        stroke-dasharray="3 3"
      />
      <g v-if="variant === 'bars'">
        <g v-for="(datum, index) in points" :key="datum.date">
          <rect
            :x="x(index) - barWidth - 1"
            :y="y(datum.events)"
            :height="161 - y(datum.events)"
            :width="barWidth"
            :fill="eventColor"
            rx="1"
          />
          <rect
            :x="x(index) + 1"
            :y="y(datum.outcomes)"
            :height="161 - y(datum.outcomes)"
            :width="barWidth"
            :fill="outcomeColor"
            rx="1"
          />
        </g>
      </g>
      <template v-else>
        <polygon
          :points="`${x(0)},161 ${pointsFor('events')} ${x(points.length - 1)},161`"
          :fill="eventColor"
          opacity=".12"
        />
        <polyline
          :points="pointsFor('events')"
          fill="none"
          :stroke="eventColor"
          stroke-width="2.2"
          vector-effect="non-scaling-stroke"
        />
        <polyline
          :points="pointsFor('outcomes')"
          fill="none"
          :stroke="outcomeColor"
          stroke-width="2"
          stroke-dasharray="5 4"
          vector-effect="non-scaling-stroke"
        />
        <circle
          :cx="x(pointIndex)"
          :cy="y(point.events)"
          r="4.5"
          fill="var(--color-action)"
        />
        <circle
          :cx="x(pointIndex)"
          :cy="y(point.outcomes)"
          r="2.6"
          :fill="outcomeColor"
        />
      </template>
    </svg>
    <div class="text-muted flex justify-between text-xs tabular-nums">
      <span v-if="points[0]">{{ formatDay(points[0].date) }}</span>
      <span v-if="points.length > 1 && points.at(-1)">{{
        formatDay(points.at(-1)!.date)
      }}</span>
    </div>
    <label
      v-if="points.length > 1"
      class="trend-selector mt-2 flex items-center gap-2 text-xs"
    >
      Inspect period
      <input
        v-model.number="pointIndex"
        type="range"
        min="0"
        :max="points.length - 1"
        :aria-valuetext="`${point.date}: ${point.events} recorded events, ${point.outcomes} current outcomes`"
      />
    </label>
  </div>
</template>
