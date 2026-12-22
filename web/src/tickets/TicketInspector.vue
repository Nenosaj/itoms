<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import UiIcon from "../components/ui/UiIcon.vue";
import {
  activityNames,
  dateLabel,
  kinds,
  request,
  statuses,
  type TicketDetail,
} from "./api";

const props = defineProps<{ id: number; reference: string }>();
defineEmits<{ close: [] }>();
const heading = ref<HTMLElement>();
const record = ref<TicketDetail>();
const error = ref("");
const attempt = ref(0);

watch(
  () => [props.id, attempt.value],
  async (_, __, onCleanup) => {
    const controller = new AbortController();
    onCleanup(() => controller.abort());
    record.value = undefined;
    error.value = "";
    await nextTick();
    heading.value?.focus();
    try {
      const result = await request<TicketDetail>("/" + props.id, {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) record.value = result;
    } catch (cause) {
      if (!controller.signal.aborted) {
        error.value =
          cause instanceof Error
            ? cause.message
            : "Ticket could not be loaded.";
      }
    }
  },
  { immediate: true },
);
</script>

<template>
  <aside
    id="ticket-inspector"
    aria-labelledby="ticket-inspector-heading"
    class="ticket-inspector min-w-0 space-y-5"
    @keydown.esc.stop="$emit('close')"
  >
    <div class="flex flex-wrap justify-between gap-2">
      <a :href="'#tickets/' + id" class="ui-button ui-button-secondary">
        Open full ticket <UiIcon name="chevron" />
      </a>
      <button
        class="ui-button ui-button-ghost ui-button-icon"
        aria-label="Close ticket inspector"
        @click="$emit('close')"
      >
        <UiIcon name="close" />
      </button>
    </div>
    <div>
      <p class="text-muted text-xs">{{ reference }}</p>
      <h2
        id="ticket-inspector-heading"
        ref="heading"
        tabindex="-1"
        class="mt-1 text-2xl font-semibold tracking-tight wrap-anywhere"
      >
        {{ record?.title ?? "Ticket preview" }}
      </h2>
    </div>
    <div v-if="error" class="workspace-message workspace-error" role="alert">
      <div>
        <p>{{ error }}</p>
        <button class="ui-button ui-button-secondary mt-2" @click="attempt++">
          Retry preview
        </button>
      </div>
    </div>
    <p v-else-if="!record" class="text-muted text-sm" role="status">
      Loading ticket…
    </p>
    <template v-else>
      <section aria-label="Description">
        <h3 class="font-semibold">Description</h3>
        <p class="text-muted mt-1 text-sm wrap-anywhere whitespace-pre-wrap">
          {{ record.description || "No description recorded." }}
        </p>
      </section>
      <section class="bg-subtle rounded-lg p-3" aria-label="Ticket properties">
        <h3 class="text-sm font-semibold">Properties</h3>
        <dl class="mt-2 grid grid-cols-2 gap-3 text-xs">
          <div>
            <dt class="text-muted">Status</dt>
            <dd>{{ statuses[record.status] }}</dd>
          </div>
          <div>
            <dt class="text-muted">Priority</dt>
            <dd>P{{ record.priority }}</dd>
          </div>
          <div>
            <dt class="text-muted">Type</dt>
            <dd>{{ kinds[record.kind] }}</dd>
          </div>
          <div>
            <dt class="text-muted">Assigned to</dt>
            <dd class="wrap-anywhere">
              {{
                record.assignees.map(({ username }) => username).join(", ") ||
                "Unassigned"
              }}
            </dd>
          </div>
        </dl>
      </section>
      <section aria-label="Recent ticket activity">
        <h3 class="font-semibold">Recent activity</h3>
        <p v-if="!record.activity.length" class="text-muted mt-2 text-sm">
          No activity recorded.
        </p>
        <ol v-else class="activity-timeline text-sm">
          <li
            v-for="event in record.activity.slice(0, 4)"
            :key="event.id"
            class="py-3"
          >
            <p class="wrap-anywhere">
              <strong>{{ event.actor }}</strong> ·
              {{ activityNames[event.kind] }}
            </p>
            <time :datetime="event.occurred_at" class="text-muted text-xs">{{
              dateLabel(event.occurred_at)
            }}</time>
            <p v-if="event.note" class="text-muted mt-1 wrap-anywhere">
              {{ event.note }}
            </p>
          </li>
        </ol>
      </section>
    </template>
  </aside>
</template>
