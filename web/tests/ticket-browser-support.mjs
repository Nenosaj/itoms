import assert from "node:assert/strict";
import { once } from "node:events";
import { createRequire } from "node:module";
import { createServer as createSocket } from "node:net";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const requireTools = createRequire(
  new URL("./browser-tools/package.json", import.meta.url),
);
export const { chromium } = requireTools("playwright-core");
const { TOTP, Secret } = requireTools("otpauth");
const appRoot = fileURLToPath(new URL("../", import.meta.url));

export async function startFrontend({ api, port = 0 } = {}) {
  if (!port) {
    const socket = createSocket().listen({ host: "127.0.0.1", port: 0 });
    await once(socket, "listening");
    port = socket.address().port;
    await new Promise((resolve, reject) =>
      socket.close((error) => (error ? reject(error) : resolve())),
    );
  }
  const config = { host: "127.0.0.1", port, strictPort: true, open: false };
  if (api) config.proxy = { "/api": api };
  const vite = await createServer({
    root: appRoot,
    configFile: fileURLToPath(new URL("../vite.config.ts", import.meta.url)),
    server: config,
    logLevel: "error",
  });
  try {
    await vite.listen();
    const address = vite.httpServer.address();
    return {
      origin: "http://127.0.0.1:" + address.port,
      close: () => vite.close(),
    };
  } catch (error) {
    await vite.close();
    throw error;
  }
}

export function launch() {
  return chromium.launch({ channel: "chrome", chromiumSandbox: true });
}

export const button = (page, name) =>
  page.getByRole("button", { name, exact: true });
export const label = (page, name) => page.getByLabel(name, { exact: true });
export const heading = (page, name) =>
  page.getByRole("heading", { name, exact: true });

export async function openModule(page, name) {
  const drawer = button(page, "Open navigation");
  if (await drawer.isVisible()) await drawer.click();
  await page
    .getByRole("navigation", { name: "Application" })
    .getByRole("link", { name, exact: true })
    .click();
}

export async function submit(page, caption, method, path, expected) {
  const response = page.waitForResponse(
    (result) =>
      result.request().method() === method &&
      new URL(result.url()).pathname === path,
  );
  await button(page, caption).click();
  const result = await response;
  assert.equal(result.status(), expected, method + " " + path);
  return result;
}

export async function enroll(page, origin, username, password) {
  await page.goto(origin + "/#tickets");
  await label(page, "Username").fill(username);
  try {
    await label(page, "Password").fill(password);
  } catch {
    throw new Error("Could not enter the synthetic password");
  }
  await submit(page, "Sign in", "POST", "/api/auth/login", 200);
  const setup = page.getByLabel("Authenticator setup key");
  await setup.waitFor();
  const seed = (await setup.textContent()).trim();
  const code = new TOTP({
    secret: Secret.fromBase32(seed),
    period: 30,
    digits: 6,
    algorithm: "SHA1",
  }).generate();
  try {
    await label(page, "Authenticator code").fill(code);
  } catch {
    throw new Error("Could not enter the synthetic MFA code");
  }
  await submit(page, "Verify", "POST", "/api/auth/mfa", 200);
  await button(page, "I saved the codes").click();
  await heading(page, "Tickets").waitFor();
}

export async function fillTicket(page, title, kind = "incident") {
  await label(page, "Title").fill(title);
  await label(page, "Description").fill("Reproduced in the synthetic lab.");
  await label(page, "Requester name").fill("Browser Requester");
  await label(page, "Department").fill("Browser lab");
  await label(page, "Classification").selectOption(kind);
  await label(page, "Category").selectOption("Network");
}

export async function checkReflow(page, width, scheme) {
  await page.setViewportSize({ width, height: 900 });
  await page.emulateMedia({ colorScheme: scheme });
  const size = await page.evaluate(() => ({
    viewport: innerWidth,
    content: document.documentElement.scrollWidth,
    background: getComputedStyle(document.body).backgroundColor,
  }));
  assert(
    size.content <= size.viewport,
    `${width}px ${scheme} overflowed: ${size.content}`,
  );
  return size.background;
}
