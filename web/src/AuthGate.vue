<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import ItomsBrand from "./components/ItomsBrand.vue";

type Profile = { username: string; role: "admin" | "operator" };
defineProps<{ settings?: boolean }>();
const emit = defineEmits<{ accountCreated: [] }>();
const profile = ref<Profile | null>(null);
const step = ref<"loading" | "login" | "mfa" | "account">("loading");
const busy = ref(false);
const error = ref("");
const notice = ref("");
const username = ref("");
const password = ref("");
const code = ref("");
const enrollmentKey = ref("");
const recovery = ref(false);
const replacementKey = ref("");
const replacementCode = ref("");
const recoveryCodes = ref<string[]>([]);
const recoveryPassword = ref("");
const recoveryTotp = ref("");
const currentPassword = ref("");
const newPassword = ref("");
const peer = ref("");
const peerPassword = ref("");
const peerRole = ref<Profile["role"]>("admin");
const showApplication = computed(
  () => step.value === "account" && !recoveryCodes.value.length,
);

async function request<T>(path: string, body?: object): Promise<T> {
  const response = await fetch("/api/auth/" + path, {
    method: body ? "POST" : "GET",
    headers: body ? { "Content-Type": "application/json" } : undefined,
    body: body ? JSON.stringify(body) : undefined,
    cache: "no-store",
    redirect: "error",
  });
  if (!response.ok) {
    const payload = await response.json().catch(() => null);
    throw new Error(payload?.error ?? "The request failed. Try again.");
  }
  return response.status === 204 || response.status === 201
    ? (undefined as T)
    : response.json();
}

async function run(action: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  notice.value = "";
  try {
    await action();
  } catch (cause) {
    error.value =
      cause instanceof Error ? cause.message : "The request failed.";
  } finally {
    busy.value = false;
  }
}

async function loadProfile() {
  profile.value = await request<Profile>("session");
  step.value = "account";
}

onMounted(async () => {
  try {
    const response = await fetch("/api/auth/session", { cache: "no-store" });
    if (response.status === 401) {
      step.value = "login";
      return;
    }
    if (!response.ok) throw new Error();
    profile.value = await response.json();
    step.value = "account";
  } catch {
    step.value = "login";
    error.value = "Authentication is unavailable. Try again.";
  }
});

const login = () =>
  run(async () => {
    const input = { username: username.value, password: password.value };
    password.value = "";
    const challenge = await request<{ enrollment_key: string | null }>(
      "login",
      input,
    );
    enrollmentKey.value = challenge.enrollment_key ?? "";
    code.value = "";
    recovery.value = false;
    step.value = "mfa";
  });

const verify = () =>
  run(async () => {
    const input = {
      code: code.value,
      recovery: recovery.value,
      replacement_code: replacementKey.value
        ? replacementCode.value
        : undefined,
    };
    code.value = "";
    replacementCode.value = "";
    const result = await request<{ recovery_codes: string[] }>("mfa", input);
    enrollmentKey.value = "";
    replacementKey.value = "";
    recoveryCodes.value = result.recovery_codes;
    await loadProfile();
  });

const startReset = () =>
  run(async () => {
    const result = await request<{ enrollment_key: string }>("mfa/reset", {});
    replacementKey.value = result.enrollment_key;
    code.value = "";
    recovery.value = true;
  });

const regenerate = () =>
  run(async () => {
    const input = {
      password: recoveryPassword.value,
      code: recoveryTotp.value,
    };
    recoveryPassword.value = "";
    recoveryTotp.value = "";
    const result = await request<{ recovery_codes: string[] }>(
      "recovery-codes",
      input,
    );
    recoveryCodes.value = result.recovery_codes;
    notice.value = "Previous recovery codes were invalidated.";
  });

function signedOut() {
  profile.value = null;
  recoveryCodes.value = [];
  enrollmentKey.value = "";
  replacementKey.value = "";
  replacementCode.value = "";
  recoveryPassword.value = "";
  recoveryTotp.value = "";
  currentPassword.value = "";
  newPassword.value = "";
  peerPassword.value = "";
  code.value = "";
  step.value = "login";
}

const logout = () =>
  run(async () => {
    await request("logout", {});
    signedOut();
  });

const changePassword = () =>
  run(async () => {
    const input = {
      current_password: currentPassword.value,
      new_password: newPassword.value,
    };
    currentPassword.value = "";
    newPassword.value = "";
    await request("password", input);
    signedOut();
    notice.value = "Password changed. Sign in again.";
  });

const createAccount = () =>
  run(async () => {
    const input = {
      username: peer.value,
      password: peerPassword.value,
      role: peerRole.value,
    };
    peerPassword.value = "";
    await request("users", input);
    emit("accountCreated");
    notice.value =
      "Account created. The recipient will enroll MFA at first sign-in.";
    peer.value = "";
  });
</script>

<template>
  <component
    :is="showApplication ? 'section' : 'main'"
    :class="
      showApplication
        ? error || notice
          ? 'auth-banner'
          : 'contents'
        : 'auth-page'
    "
  >
    <div
      :class="
        showApplication ? 'mx-auto max-w-4xl space-y-4' : 'auth-panel space-y-4'
      "
    >
      <div v-if="!showApplication" class="mb-6"><ItomsBrand /></div>
      <p v-if="error" role="alert" class="workspace-message workspace-error">
        {{ error }}
      </p>
      <p v-if="notice" role="status" class="workspace-message">{{ notice }}</p>
      <p v-if="step === 'loading'" role="status">Checking session…</p>

      <form
        v-if="step === 'login'"
        class="grid max-w-md gap-3"
        @submit.prevent="login"
      >
        <h1 class="text-3xl font-semibold tracking-tight">Sign in</h1>
        <label
          >Username
          <input
            id="sign-in-username"
            name="username"
            v-model="username"
            autocomplete="username"
            required
            maxlength="64"
        /></label>
        <label
          >Password
          <input
            id="sign-in-password"
            name="password"
            v-model="password"
            type="password"
            autocomplete="current-password"
            required
            maxlength="256"
        /></label>
        <button :disabled="busy">Sign in</button>
      </form>

      <form
        v-if="step === 'mfa'"
        class="grid max-w-md gap-3"
        @submit.prevent="verify"
      >
        <h1 class="text-3xl font-semibold tracking-tight">
          {{
            replacementKey
              ? "Reset authenticator"
              : enrollmentKey
                ? "Set up your authenticator"
                : "Verify your identity"
          }}
        </h1>
        <template v-if="enrollmentKey">
          <p>
            Enter this key in your authenticator. Select time-based codes with 6
            digits and a 30-second interval.
          </p>
          <output
            aria-label="Authenticator setup key"
            class="break-all font-mono"
            >{{ enrollmentKey }}</output
          >
        </template>
        <label v-else class="flex items-center gap-2">
          <input v-model="recovery" type="checkbox" /> Use a recovery code
        </label>
        <label>
          {{ recovery ? "Recovery code" : "Authenticator code" }}
          <input
            v-model="code"
            :inputmode="recovery ? 'text' : 'numeric'"
            autocomplete="one-time-code"
            :maxlength="recovery ? 32 : 6"
            required
          />
        </label>
        <template v-if="replacementKey">
          <p>
            Enter the new key in your replacement authenticator. Use a recovery
            code or a code from your current authenticator above.
          </p>
          <output
            aria-label="Replacement authenticator key"
            class="break-all font-mono"
            >{{ replacementKey }}</output
          >
          <label
            >Replacement authenticator code
            <input
              v-model="replacementCode"
              inputmode="numeric"
              autocomplete="off"
              maxlength="6"
              required
            />
          </label>
        </template>
        <div class="flex flex-wrap gap-3">
          <button :disabled="busy">
            {{ replacementKey ? "Confirm reset" : "Verify" }}
          </button>
          <button
            v-if="!enrollmentKey && !replacementKey"
            type="button"
            :disabled="busy"
            @click="startReset"
          >
            Reset authenticator
          </button>
          <button type="button" :disabled="busy" @click="logout">Cancel</button>
        </div>
      </form>

      <section
        v-if="step === 'account' && profile"
        class="space-y-4"
        aria-label="Account security"
      >
        <div
          v-if="!showApplication"
          class="flex flex-wrap items-center justify-between gap-3"
        >
          <p>
            Signed in as <strong>{{ profile.username }}</strong> ({{
              profile.role
            }})
          </p>
          <button :disabled="busy" @click="logout">Sign out</button>
        </div>
        <div v-if="recoveryCodes.length" class="space-y-3">
          <h2 class="font-semibold">Save your recovery codes</h2>
          <p>
            Each code works once. Store these securely before continuing. This
            page displays them only once.
          </p>
          <ul class="font-mono text-sm">
            <li v-for="item in recoveryCodes" :key="item" class="break-all">
              {{ item }}
            </li>
          </ul>
          <button @click="recoveryCodes = []">I saved the codes</button>
        </div>
        <Teleport
          v-if="settings && showApplication"
          defer
          to="#account-security-controls"
        >
          <form
            class="mt-4 grid max-w-md gap-3"
            @submit.prevent="changePassword"
          >
            <h2 class="font-semibold">Change password</h2>
            <label
              >Current password
              <input
                v-model="currentPassword"
                type="password"
                autocomplete="current-password"
                maxlength="256"
                required
            /></label>
            <label
              >New password (at least 15 characters)
              <input
                v-model="newPassword"
                type="password"
                autocomplete="new-password"
                minlength="15"
                maxlength="256"
                required
            /></label>
            <button :disabled="busy">Change password and sign out</button>
          </form>
          <form class="mt-6 grid max-w-md gap-3" @submit.prevent="regenerate">
            <h2 class="font-semibold">Replace recovery codes</h2>
            <p>
              Replacing the codes invalidates the previous set. Use a fresh
              authenticator code.
            </p>
            <label
              >Password for recovery codes
              <input
                v-model="recoveryPassword"
                type="password"
                autocomplete="current-password"
                maxlength="256"
                required
              />
            </label>
            <label
              >Authenticator code for recovery codes
              <input
                v-model="recoveryTotp"
                inputmode="numeric"
                autocomplete="one-time-code"
                maxlength="6"
                required
              />
            </label>
            <button :disabled="busy">Replace recovery codes</button>
          </form>
        </Teleport>
        <Teleport
          v-if="settings && showApplication && profile.role === 'admin'"
          defer
          to="#account-administration-controls"
        >
          <form
            class="mt-6 grid max-w-md gap-3"
            @submit.prevent="createAccount"
          >
            <h2 class="font-semibold">Create local account</h2>
            <label
              >Username (3–64 letters, numbers, dots, underscores or hyphens)
              <input
                v-model="peer"
                autocomplete="off"
                minlength="3"
                maxlength="64"
                required
            /></label>
            <label
              >Initial password (at least 15 characters)
              <input
                v-model="peerPassword"
                type="password"
                autocomplete="new-password"
                minlength="15"
                maxlength="256"
                required
            /></label>
            <div>
              <label for="new-account-role">Role</label>
              <select id="new-account-role" v-model="peerRole">
                <option value="admin">Administrator</option>
                <option value="operator">Operator</option>
              </select>
            </div>
            <button :disabled="busy">Create account</button>
          </form>
        </Teleport>
      </section>
    </div>
  </component>
  <slot
    v-if="showApplication && profile"
    :profile="profile"
    :sign-out="logout"
    :busy="busy"
  />
</template>

<style scoped>
@reference "./style.css";
input:not([type="checkbox"]),
select {
  @apply border-control-line bg-background mt-1 block min-h-control w-full rounded-md border px-3 py-2;
}
button {
  @apply bg-action text-on-action hover:bg-action-hover min-h-control w-fit rounded-md px-4 py-2 text-sm font-semibold disabled:opacity-60;
}
</style>
