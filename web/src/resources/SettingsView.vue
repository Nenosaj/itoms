<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { check } from "../probes";
import { json, message, request, type Page } from "./api";

const props = defineProps<{
  username: string;
  admin: boolean;
  accountRevision: number;
}>();
type Profile = {
  username: string;
  role: string;
  display_name: string;
  version: number;
  authenticator_enrolled: boolean;
  other_sessions: number;
};
type User = {
  id: number;
  username: string;
  role: string;
  active: boolean;
  version: number;
  authenticator_enrolled: boolean;
};
type System = { application: string; version: string; timezone: string };
const section = ref("account");
const profile = ref<Profile>();
const displayName = ref("");
const accounts = ref<Page<User>>();
const after = ref(0);
const selected = ref<User>();
const adminPassword = ref("");
const adminCode = ref("");
const system = ref<System>();
const live = ref(false);
const ready = ref(false);
const error = ref("");
const notice = ref("");
const alert = ref<HTMLElement>();
const panel = ref<HTMLElement>();
const loading = ref(false);
const busy = ref(false);
const options = computed(() => ({
  account: "My Account",
  ...(props.admin ? { users: "User Administration" } : {}),
  preferences: "Application Preferences",
  system: "System Information",
}));
const theme = ref("system");
function applyTheme(value: string) {
  theme.value = value;
  document.documentElement.style.colorScheme = value === "system" ? "" : value;
}
function saveTheme() {
  applyTheme(theme.value);
  try {
    localStorage.setItem("itoms-theme", theme.value);
  } catch {
    notice.value = "Theme applied for this session.";
  }
}
async function load() {
  const current = section.value;
  error.value = "";
  loading.value = true;
  try {
    if (current === "account") {
      const data = await request<Profile>("settings/profile");
      if (section.value === current) {
        profile.value = data;
        displayName.value = data.display_name;
      }
    } else if (current === "users") {
      accounts.value = await request<Page<User>>(
        `settings/users?after=${after.value}`,
      );
      selected.value = undefined;
    } else if (current === "system") {
      [system.value, live.value, ready.value] = await Promise.all([
        request<System>("settings/system"),
        check("health"),
        check("ready"),
      ]);
    }
  } catch (cause) {
    if (section.value === current) showError(cause);
  } finally {
    if (section.value === current) loading.value = false;
  }
}
async function reload() {
  await load();
  if (!error.value) panel.value?.focus();
}
function showError(cause: unknown) {
  error.value = message(cause);
  void nextTick(() => alert.value?.focus());
}
async function mutate(action: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  notice.value = "";
  try {
    await action();
  } catch (cause) {
    showError(cause);
  } finally {
    busy.value = false;
  }
}
function choose(value: string) {
  section.value = value;
  notice.value = "";
  selected.value = undefined;
  adminPassword.value = "";
  adminCode.value = "";
  void load();
  void nextTick(() => panel.value?.focus());
}
const saveProfile = () =>
  mutate(async () => {
    await request(
      "settings/profile",
      json("PUT", {
        version: profile.value?.version,
        display_name: displayName.value,
      }),
    );
    await load();
    if (!error.value) notice.value = "Profile saved.";
  });
const revoke = () =>
  mutate(async () => {
    await request("settings/sessions/revoke-others", json("POST", {}));
    await load();
    if (!error.value) notice.value = "Other sessions signed out.";
  });
const changeStatus = () =>
  mutate(async () => {
    const account = selected.value;
    if (!account) return;
    const data = {
      active: !account.active,
      version: account.version,
      password: adminPassword.value,
      code: adminCode.value,
    };
    adminPassword.value = "";
    adminCode.value = "";
    await request(`settings/users/${account.id}`, json("PUT", data));
    selected.value = undefined;
    await load();
    if (!error.value)
      notice.value = data.active
        ? "Account activated."
        : "Account deactivated and its sessions revoked.";
  });
watch(
  () => props.accountRevision,
  () => {
    if (section.value === "users") void load();
  },
);
watch(selected, () => {
  adminPassword.value = "";
  adminCode.value = "";
});
onMounted(() => {
  try {
    const stored = localStorage.getItem("itoms-theme");
    if (stored === "light" || stored === "dark") theme.value = stored;
  } catch {
    /* System theme remains available. */
  }
  void load();
});
</script>

<template>
  <section class="tasks mx-auto max-w-5xl space-y-5">
    <h1 class="text-3xl font-bold" tabindex="-1">Settings</h1>
    <p class="text-muted text-sm">
      Manage your profile, security and workspace preferences.
    </p>
    <nav aria-label="Settings sections" class="segmented-control">
      <button
        v-for="(label, key) in options"
        :key="key"
        type="button"
        class="task-secondary"
        :aria-pressed="section === key"
        @click="choose(key)"
      >
        {{ label }}
      </button>
    </nav>
    <div class="workspace-section space-y-4">
      <h2 ref="panel" class="text-xl font-semibold" tabindex="-1">
        {{ options[section as keyof typeof options] }}
      </h2>
      <p v-if="error" ref="alert" role="alert" tabindex="-1">
        {{ error }} <button class="task-link" @click="reload">Reload</button>
      </p>
      <p v-if="notice" role="status">{{ notice }}</p>
      <p v-if="loading" role="status">Loading settings…</p>
      <template v-if="section === 'account'">
        <template v-if="profile">
          <dl class="grid gap-3 sm:grid-cols-2">
            <div>
              <dt class="font-semibold">Username</dt>
              <dd>{{ profile.username }}</dd>
            </div>
            <div>
              <dt class="font-semibold">Role</dt>
              <dd>
                {{ profile.role === "admin" ? "Administrator" : "Operator" }}
              </dd>
            </div>
            <div>
              <dt class="font-semibold">Authenticator</dt>
              <dd>
                {{
                  profile.authenticator_enrolled
                    ? "Enrolled"
                    : "Pending enrollment"
                }}
              </dd>
            </div>
            <div>
              <dt class="font-semibold">Other signed-in sessions</dt>
              <dd>{{ profile.other_sessions }}</dd>
            </div>
          </dl>
          <form class="grid max-w-md gap-2" @submit.prevent="saveProfile">
            <label
              >Display name <input v-model="displayName" maxlength="100"
            /></label>
            <button class="task-secondary justify-self-start" :disabled="busy">
              Save profile
            </button>
          </form>
          <button
            class="task-secondary"
            :disabled="busy || profile.other_sessions === 0"
            @click="revoke"
          >
            Sign out other sessions
          </button>
          <p class="text-muted text-sm">
            To replace your authenticator, sign out and use Reset authenticator
            after entering your password. You’ll need your existing
            authenticator or a recovery code.
          </p>
        </template>
      </template>
      <template v-else-if="section === 'users'">
        <p class="text-muted text-sm">
          Administrators and operators have equal access to operational records.
          Administrators can also manage accounts and view security activity.
        </p>
        <p v-if="accounts && !accounts.items.length">
          No staff accounts on this page.
        </p>
        <ul v-if="accounts?.items.length" class="divide-line divide-y">
          <li
            v-for="account in accounts.items"
            :key="account.id"
            class="flex flex-wrap items-center justify-between gap-3 py-3"
          >
            <div>
              <p class="wrap-anywhere font-semibold">{{ account.username }}</p>
              <p class="text-muted text-sm">
                {{ account.role === "admin" ? "Administrator" : "Operator" }} ·
                {{ account.active ? "Active" : "Inactive" }} ·
                {{
                  account.authenticator_enrolled
                    ? "Authenticator enrolled"
                    : "Authenticator pending"
                }}
              </p>
            </div>
            <button
              v-if="account.username !== username"
              class="task-secondary"
              :aria-label="`${account.active ? 'Deactivate' : 'Activate'} ${account.username}`"
              @click="selected = account"
            >
              {{ account.active ? "Deactivate" : "Activate" }}
            </button>
          </li>
        </ul>
        <div v-if="after || accounts?.more" class="flex gap-2">
          <button
            class="task-secondary"
            :disabled="!after || loading"
            @click="
              after = 0;
              load();
            "
          >
            First page
          </button>
          <button
            class="task-secondary"
            :disabled="!accounts?.more || loading"
            @click="
              after = accounts?.items.at(-1)?.id ?? 0;
              load();
            "
          >
            Next page
          </button>
        </div>
        <form
          v-if="selected"
          class="border-line grid max-w-md gap-3 rounded-md border p-3"
          @submit.prevent="changeStatus"
        >
          <h3 class="font-semibold">
            {{ selected.active ? "Deactivate" : "Activate" }}
            {{ selected.username }}
          </h3>
          <p v-if="selected.active" class="text-muted text-sm">
            Deactivation signs this account out on all devices.
          </p>
          <label
            >Your password
            <input
              v-model="adminPassword"
              type="password"
              autocomplete="current-password"
              maxlength="256"
              required
          /></label>
          <label
            >Fresh authenticator code
            <input
              v-model="adminCode"
              inputmode="numeric"
              autocomplete="one-time-code"
              pattern="[0-9]{6}"
              maxlength="6"
              required
          /></label>
          <div class="flex flex-wrap gap-2">
            <button class="task-primary" :disabled="busy">
              {{
                selected.active ? "Confirm deactivation" : "Confirm activation"
              }}
            </button>
            <button
              type="button"
              class="task-secondary"
              @click="selected = undefined"
            >
              Cancel
            </button>
          </div>
        </form>
      </template>
      <template v-else-if="section === 'preferences'">
        <label class="max-w-xs"
          >Theme on this browser
          <select v-model="theme" @change="saveTheme">
            <option value="system">Use device setting</option>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
          </select></label
        >
        <p>Operating timezone · Asia/Manila</p>
      </template>
      <template v-else-if="system">
        <dl class="grid gap-3 sm:grid-cols-2">
          <div>
            <dt class="font-semibold">Application</dt>
            <dd>{{ system.application }} {{ system.version }}</dd>
          </div>
          <div>
            <dt class="font-semibold">Operating timezone</dt>
            <dd>{{ system.timezone }}</dd>
          </div>
          <div>
            <dt class="font-semibold">API health</dt>
            <dd>
              {{ loading ? "Checking…" : live ? "Available" : "Unavailable" }}
            </dd>
          </div>
          <div>
            <dt class="font-semibold">Database readiness</dt>
            <dd>
              {{ loading ? "Checking…" : ready ? "Ready" : "Unavailable" }}
            </dd>
          </div>
        </dl>
        <button class="task-secondary" :disabled="loading" @click="load">
          Check again
        </button>
      </template>
      <div
        v-show="section === 'account'"
        id="account-security-controls"
        class="space-y-4"
      ></div>
      <div
        v-show="section === 'users'"
        id="account-administration-controls"
      ></div>
    </div>
  </section>
</template>
