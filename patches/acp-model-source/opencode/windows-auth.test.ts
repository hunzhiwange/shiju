import { expect, test } from "bun:test"
import { fileURLToPath } from "node:url"

// Installed into the fixed source export by prepare-windows.py. Use separate
// processes so each module singleton and Effect ConfigProvider starts fresh.
const cwd = fileURLToPath(new URL("../..", import.meta.url))
const probe = `
  const { Effect, Option, Redacted } = await import("effect")
  const { ServerAuth } = await import("./src/server/auth")
  const { Flag } = await import("@opencode-ai/core/flag/flag")
  const config = await Effect.runPromise(Effect.gen(function* () {
    return yield* ServerAuth.Config
  }).pipe(Effect.provide(ServerAuth.Config.layer)))
  const header = ServerAuth.headers()?.Authorization
  const bytes = header ? Buffer.from(header.slice(6), "base64").toString() : ""
  const [username, password] = bytes.split(":")
  const before = password
  Flag.OPENCODE_SERVER_PASSWORD = "late-override"
  Flag.OPENCODE_SERVER_USERNAME = "late-user"
  const wrong = ServerAuth.authorized({ username, password: Redacted.make("wrong") }, config)
  const matches = ServerAuth.authorized({ username, password: Redacted.make(password ?? "") }, config)
  const stable = ServerAuth.headers()?.Authorization === header
  const secretInEnv = Object.values(process.env).includes(password)
  console.log(JSON.stringify({required: ServerAuth.required(config), matches, wrong, stable,
    username, random: /^[0-9a-f]{64}$/.test(password ?? ""), secretInEnv,
    inherited: before === "inherited-password",
    fingerprint: new Bun.CryptoHasher("sha256").update(header ?? "").digest("hex")}))
`

async function run(args: string[]) {
  const child = Bun.spawn([process.execPath, "-e", probe, ...args], {
    cwd,
    env: { ...process.env, OPENCODE_SERVER_PASSWORD: "inherited-password", OPENCODE_SERVER_USERNAME: "inherited-user" },
    stdout: "pipe",
    stderr: "pipe",
  })
  const output = await new Response(child.stdout).text()
  const errors = await new Response(child.stderr).text()
  expect(await child.exited).toBe(0)
  // Failure messages never include the header, password or the captured stderr.
  expect(errors.includes("inherited-password")).toBe(false)
  return JSON.parse(output.trim())
}

test.skipIf(process.platform !== "win32")("Windows ACP shares one owned credential with SDK and Effect auth", async () => {
  const result = await run(["acp"])
  expect(result).toMatchObject({ required: true, matches: true, wrong: false, stable: true,
    username: "opencode", random: true, secretInEnv: false, inherited: false })
  const other = await run(["acp"])
  expect(other.fingerprint).not.toBe(result.fingerprint)
})

test("non-ACP commands retain explicit CLI credentials", async () => {
  const result = await run([])
  expect(result).toMatchObject({ required: true, matches: true, username: "inherited-user",
    random: false, inherited: true })
})
