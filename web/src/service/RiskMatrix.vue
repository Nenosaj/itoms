<script setup lang="ts">
const props = defineProps<{
  initial: { likelihood: number; impact: number };
  residual?: { likelihood: number; impact: number };
}>();
const levels = [1, 2, 3, 4, 5];
function severity(score: number) {
  if (score <= 4) return "Low";
  if (score <= 11) return "Medium";
  if (score <= 19) return "High";
  return "Critical";
}
function positions(likelihood: number, impact: number) {
  const matches = (rating?: { likelihood: number; impact: number }) =>
    rating?.likelihood === likelihood && rating.impact === impact;
  return [
    matches(props.initial) ? "Initial" : "",
    matches(props.residual) ? "Residual" : "",
  ].filter(Boolean);
}
</script>

<template>
  <section class="workspace-section mt-4" aria-label="Risk assessment matrix">
    <div
      class="ui-table-frame"
      tabindex="0"
      role="region"
      aria-label="Risk matrix table"
    >
      <table class="risk-matrix">
        <caption class="px-3 py-2 text-left text-sm font-semibold">
          Likelihood × impact
        </caption>
        <thead>
          <tr>
            <th scope="col">Likelihood</th>
            <th v-for="impact in levels" :key="impact" scope="col">
              <span class="sr-only">Impact </span>{{ impact }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="likelihood in [5, 4, 3, 2, 1]" :key="likelihood">
            <th scope="row">{{ likelihood }}</th>
            <td
              v-for="impact in levels"
              :key="impact"
              :data-level="severity(impact * likelihood)"
              :class="{ 'is-assessed': positions(likelihood, impact).length }"
            >
              {{ impact * likelihood }}
              <span class="sr-only">{{ severity(impact * likelihood) }}</span>
              <strong
                v-for="label in positions(likelihood, impact)"
                :key="label"
                >{{ label }}</strong
              >
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>
