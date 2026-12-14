export const expected = { health: "ok", ready: "ready" } as const;
export type Probe = keyof typeof expected;

export async function check(probe: Probe, request = fetch): Promise<boolean> {
  try {
    const response = await request(`/api/${probe}`, {
      signal: AbortSignal.timeout(5000),
      cache: "no-store",
      redirect: "error",
    });
    return (
      response.status === 200 &&
      (await response.json()).status === expected[probe]
    );
  } catch {
    return false;
  }
}
