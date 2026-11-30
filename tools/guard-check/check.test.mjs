import { test } from "node:test";
import assert from "node:assert/strict";
import { check, enumerateRules, exitCode } from "./check.mjs";

// Public testnet addresses and keys from NOTES §12.10; any valid strings would do.
const ACCOUNT = "CAOZXXNT7PXIN53GVG5Y74GEIJFYQ47CUSOA42KKOT3A4P7U7YZZXFD4";
const GUARD = "CCBIQ42GNBVCKFGXXYYMJ74LQNYOCQ7N55Z6GTZ6AOBBFRYGVDI7UHP7";
const SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
const VERIFIER = "CDRXRSR5GP2CH44ZV5YN4QYNXGSV6EVYZ2OPP3EYD6MDVA4IS5RN2TLR";
const THRESHOLD = "CBB4AFINYDKR2PJPFRBYMDVB4BRJIUOYXROP7S5IOBSJ4WAGHLM4S2R4";
const X = "GC44VHM3ARONNNUAY2AFRMY3EYZVZAD7POFPXTPDVCLXPHIQ7GHOO7JR";
const OWNER = { key: "5d".repeat(32), address: "GOWNER" };
const AGENT = { key: "91".repeat(32), address: "GAGENT" };
const OTHER = { key: "aa".repeat(32), address: "GOTHER" };
const HIGH_TTL = 600_000;
const LOW_TTL = 400_000;

const ext = (who) => ({ kind: "External", verifier: VERIFIER, key: who.key });
const guardPolicy = { address: GUARD, kind: "recipient-guard" };

function healthy() {
  return {
    account: ACCOUNT, guard: GUARD, latestLedger: 1000,
    rules: [
      {
        id: 0, name: "owner", type: "Default", target: null, signers: [ext(OWNER)], policies: [],
        validUntil: null, ttl: { rule: HIGH_TTL, signers: [HIGH_TTL], guard: null }, guard: null,
      },
      {
        id: 1, name: "agent", type: "CallContract", target: SAC, signers: [ext(AGENT)], policies: [guardPolicy],
        validUntil: null, ttl: { rule: HIGH_TTL, signers: [HIGH_TTL], guard: HIGH_TTL },
        guard: { installed: true, delay: 17280, recipients: [{ address: X, id: null, activeFrom: 900 }] },
      },
    ],
  };
}
const opts = (extra = {}) => ({ agents: [AGENT], owners: [OWNER], minDelay: 17280, ...extra });
const rule = (snap, id) => snap.rules.find((r) => r.id === id);
const addRule = (snap, r) => snap.rules.push({
  name: "x", target: null, signers: [], policies: [], validUntil: null,
  ttl: { rule: HIGH_TTL, signers: [HIGH_TTL], guard: null }, guard: null, ...r,
});
const has = (findings, code, ruleId) => findings.some((f) => f.code === code && (ruleId === undefined || f.ruleId === ruleId));
const severityOf = (findings, code) => findings.find((f) => f.code === code)?.severity;

test("healthy account: nothing above INFO, recipients listed", () => {
  const f = check(healthy(), opts());
  assert.deepEqual(f.filter((x) => x.severity !== "INFO"), []);
  assert.ok(has(f, "RECIPIENTS", 1));
  assert.ok(!has(f, "OWNER_NOT_CHECKED"));
  assert.equal(exitCode(f), 0);
  for (const x of f) assert.ok(x.message && x.source, `finding ${x.code} has message and source`);
});

test("CRITICAL: agent key in a Default rule", () => {
  const s = healthy();
  rule(s, 0).signers.push(ext(AGENT));
  const f = check(s, opts());
  assert.equal(severityOf(f, "AGENT_IN_DEFAULT_RULE"), "CRITICAL");
  assert.ok(has(f, "AGENT_IN_DEFAULT_RULE", 0));
  assert.equal(exitCode(f), 1);
});

test("CRITICAL: agent key in CallContract(recipient-guard)", () => {
  const s = healthy();
  addRule(s, { id: 3, type: "CallContract", target: GUARD, signers: [ext(AGENT)] });
  const f = check(s, opts());
  assert.equal(severityOf(f, "AGENT_IN_GUARD_RULE"), "CRITICAL");
  assert.ok(has(f, "AGENT_IN_GUARD_RULE", 3));
});

test("CRITICAL: agent key in CallContract(account)", () => {
  const s = healthy();
  addRule(s, { id: 3, type: "CallContract", target: ACCOUNT, signers: [ext(AGENT)] });
  const f = check(s, opts());
  assert.equal(severityOf(f, "AGENT_IN_ACCOUNT_RULE"), "CRITICAL");
  assert.ok(has(f, "AGENT_IN_ACCOUNT_RULE", 3));
});

test("agent given as G-address also matches a Delegated signer", () => {
  const s = healthy();
  rule(s, 0).signers.push({ kind: "Delegated", address: AGENT.address });
  assert.ok(has(check(s, opts()), "AGENT_IN_DEFAULT_RULE", 0));
});

test("HIGH: agent rule without recipient-guard (after remove_policy)", () => {
  const s = healthy();
  rule(s, 1).policies = [];
  rule(s, 1).guard = null;
  const f = check(s, opts());
  assert.equal(severityOf(f, "AGENT_RULE_WITHOUT_GUARD"), "HIGH");
  assert.ok(has(f, "AGENT_RULE_WITHOUT_GUARD", 1));
  assert.equal(exitCode(f), 1);
});

test("HIGH: agent key in a CreateContract rule without recipient-guard", () => {
  const s = healthy();
  addRule(s, { id: 3, type: "CreateContract", signers: [ext(AGENT)] });
  assert.ok(has(check(s, opts()), "AGENT_RULE_WITHOUT_GUARD", 3));
});

test("HIGH: recipient-guard on an admin rule", () => {
  for (const [type, target] of [["Default", null], ["CallContract", ACCOUNT], ["CallContract", GUARD]]) {
    const s = healthy();
    addRule(s, { id: 3, type, target, signers: [ext(OWNER)], policies: [guardPolicy] });
    const f = check(s, opts());
    assert.equal(severityOf(f, "GUARD_ON_ADMIN_RULE"), "HIGH", `${type}(${target})`);
    assert.ok(has(f, "GUARD_ON_ADMIN_RULE", 3));
  }
});

test("HIGH: owner rule with a foreign signer, only when --owner is given", () => {
  const s = healthy();
  rule(s, 0).signers.push(ext(OTHER));
  const f = check(s, opts());
  assert.equal(severityOf(f, "OWNER_RULE_HAS_FOREIGN_SIGNER"), "HIGH");
  assert.ok(has(f, "OWNER_RULE_HAS_FOREIGN_SIGNER", 0));

  const g = check(s, opts({ owners: [] }));
  assert.ok(!has(g, "OWNER_RULE_HAS_FOREIGN_SIGNER"));
  assert.equal(severityOf(g, "OWNER_NOT_CHECKED"), "INFO");
});

test("owner check covers CallContract(recipient-guard) and CallContract(account), not the token rule", () => {
  const s = healthy();
  addRule(s, { id: 3, type: "CallContract", target: GUARD, signers: [ext(OWNER), ext(OTHER)] });
  addRule(s, { id: 4, type: "CallContract", target: ACCOUNT, signers: [ext(OTHER)] });
  const f = check(s, opts());
  assert.ok(has(f, "OWNER_RULE_HAS_FOREIGN_SIGNER", 3));
  assert.ok(has(f, "OWNER_RULE_HAS_FOREIGN_SIGNER", 4));
  assert.ok(!has(f, "OWNER_RULE_HAS_FOREIGN_SIGNER", 1));
});

test("MEDIUM: Delegated signer in an agent rule", () => {
  const s = healthy();
  rule(s, 1).signers = [{ kind: "Delegated", address: AGENT.address }];
  const f = check(s, opts());
  assert.equal(severityOf(f, "DELEGATED_SIGNER"), "MEDIUM");
  assert.ok(has(f, "DELEGATED_SIGNER", 1));
});

test("MEDIUM: no valid admin rule, or the only one expires soon", () => {
  const expired = healthy();
  rule(expired, 0).validUntil = 999;
  assert.equal(severityOf(check(expired, opts()), "NO_ADMIN_RULE"), "MEDIUM");

  const noSigners = healthy();
  rule(noSigners, 0).signers = [];
  assert.ok(has(check(noSigners, opts()), "NO_ADMIN_RULE"));

  const soon = healthy();
  rule(soon, 0).validUntil = 1000 + 100;
  const f = check(soon, opts());
  assert.equal(severityOf(f, "ADMIN_RULE_EXPIRES_SOON"), "MEDIUM");
  assert.ok(!has(f, "NO_ADMIN_RULE"));

  const later = healthy();
  rule(later, 0).validUntil = 1000 + 200_000;
  assert.ok(!has(check(later, opts()), "ADMIN_RULE_EXPIRES_SOON"));
});

test("an admin rule that contains an agent key does not count as a safe admin rule", () => {
  const s = healthy();
  rule(s, 0).signers = [ext(AGENT)];
  assert.ok(has(check(s, opts()), "NO_ADMIN_RULE"));
});

test("MEDIUM: delay shorter than --min-delay", () => {
  const s = healthy();
  rule(s, 1).guard.delay = 30;
  const f = check(s, opts());
  assert.equal(severityOf(f, "SHORT_DELAY"), "MEDIUM");
  assert.ok(has(f, "SHORT_DELAY", 1));
  assert.ok(!has(check(s, opts({ minDelay: 30 })), "SHORT_DELAY"));
});

test("MEDIUM: rule with policies of which none checks signers", () => {
  const s = healthy();
  addRule(s, { id: 3, type: "CallContract", target: SAC, signers: [ext(OWNER)], policies: [{ address: "CSPEND", kind: "spending_limit" }] });
  const f = check(s, opts());
  assert.equal(severityOf(f, "UNCHECKED_SIGNERS"), "MEDIUM");
  assert.ok(has(f, "UNCHECKED_SIGNERS", 3));
  assert.ok(!has(f, "UNCHECKED_SIGNERS", 1));
});

test("INFO: multiple signers, non-x402 policy, expired agent rule, guard without data", () => {
  const s = healthy();
  const r = rule(s, 1);
  r.signers.push(ext(OTHER));
  r.policies = [{ address: THRESHOLD, kind: "simple_threshold" }, guardPolicy];
  r.validUntil = 999;
  const f = check(s, opts());
  assert.equal(severityOf(f, "MULTIPLE_SIGNERS"), "INFO");
  assert.equal(severityOf(f, "NOT_X402_COMPATIBLE"), "INFO");
  assert.equal(severityOf(f, "AGENT_RULE_EXPIRED"), "INFO");

  const t = healthy();
  rule(t, 1).guard = { installed: false };
  assert.equal(severityOf(check(t, opts()), "GUARD_NOT_INSTALLED"), "INFO");
});

test("INFO: low TTL on the account's rule entries and on the recipient-guard entry", () => {
  const s = healthy();
  rule(s, 1).ttl.rule = LOW_TTL;
  const f = check(s, opts());
  assert.equal(severityOf(f, "LOW_TTL"), "INFO");
  assert.ok(f.some((x) => x.code === "LOW_TTL" && x.ruleId === 1 && /ContextRuleData/.test(x.message)));

  const g = healthy();
  rule(g, 1).ttl.guard = LOW_TTL;
  assert.ok(check(g, opts()).some((x) => x.code === "LOW_TTL" && x.ruleId === 1 && /recipient-guard/.test(x.message)));

  const signer = healthy();
  rule(signer, 1).ttl.signers = [LOW_TTL];
  assert.ok(check(signer, opts()).some((x) => x.code === "LOW_TTL" && /SignerData/.test(x.message)));
});

test("INFO: agent key not found in any rule", () => {
  const f = check(healthy(), opts({ agents: [AGENT, OTHER] }));
  assert.equal(severityOf(f, "AGENT_NOT_FOUND"), "INFO");
});

test("recipient status: Active from active_from, Pending before", () => {
  const s = healthy();
  rule(s, 1).guard.recipients.push({ address: X, id: "7", activeFrom: 1001 });
  const msg = check(s, opts()).find((x) => x.code === "RECIPIENTS").message;
  assert.match(msg, /Active/);
  assert.match(msg, /Pending\(1001\)/);
});

test("enumerateRules skips removed IDs and checks the count", async () => {
  const existing = new Map([[0, { id: 0 }], [1, { id: 1 }], [3, { id: 3 }]]);
  const fetch = async (id) => existing.get(id) ?? null;
  assert.deepEqual((await enumerateRules(4, 3, fetch)).map((r) => r.id), [0, 1, 3]);
  await assert.rejects(enumerateRules(4, 2, fetch), /count/);
});
