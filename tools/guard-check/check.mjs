// Pure checks on a snapshot of an OpenZeppelin v0.8.0 smart account. No network access here.
//
// snapshot: { account, guard, latestLedger, rules: [{
//   id, name, type: "Default" | "CallContract" | "CreateContract" | "CreateContractExternalRef",
//   target: "C…" | null,
//   signers: [{ kind: "External", verifier, key: hex } | { kind: "Delegated", address }],
//   policies: [{ address, kind: "recipient-guard" | "simple_threshold" | "weighted_threshold" | "spending_limit" | "unknown" }],
//   validUntil: number | null,
//   ttl: { rule, signers: [], guard },            // ledgers left, or null if unknown
//   guard: null | { installed: false } | { installed: true, delay, recipients: [{ address, id, activeFrom }] },
// }] }
// opts: { agents: [{ key: hex, address: "G…" }], owners: [same], minDelay }

const DAY_IN_LEDGERS = 17280;
// Both the OZ account (mod.rs:570-571) and recipient-guard (types.rs:8-9) extend once fewer than 29 days are left.
export const TTL_THRESHOLD = 29 * DAY_IN_LEDGERS;
export const EXPIRY_WARNING = 7 * DAY_IN_LEDGERS;
const SIGNER_CHECKING = new Set(["recipient-guard", "simple_threshold", "weighted_threshold"]);
const ORDER = ["CRITICAL", "HIGH", "MEDIUM", "INFO"];

const SRC = {
  req1: "SPEC §2 req. 1; NOTES N-01",
  req2: "SPEC §2 req. 2",
  req3: "SPEC §2 req. 3; NOTES N-08",
  req4: "SPEC §2 req. 4; NOTES N-05",
  req5: "SPEC §2 req. 5; NOTES N-15",
  req6: "SPEC §2 req. 2 and 6; NOTES N-04",
  lockout: "NOTES §12.1 (OZ v0.8.0 trust assumptions p.10-11); NOTES N-15",
  delay: "SPEC §2 \"Waar de wachttijd tegen beschermt\"",
  emptySigners: "SPEC §2 \"Lege signerset\" (OZ#975)",
  x402: "NOTES §12.11",
  views: "SPEC §3.6",
  guardData: "SPEC §3.6; NOTES N-16",
};

const short = (hex) => `${hex.slice(0, 8)}…${hex.slice(-4)}`;
const matches = (s, who) => (s.kind === "External" && s.key.toLowerCase() === who.key.toLowerCase())
  || (s.kind === "Delegated" && s.address === who.address);
const describe = (r) => (r.target ? `${r.type}(${r.target})` : r.type);

export function check(snap, { agents, owners = [], minDelay }) {
  const findings = [];
  const add = (severity, code, ruleId, message, source) => findings.push({ severity, code, ruleId, message, source });
  const expired = (r) => r.validUntil !== null && r.validUntil < snap.latestLedger;
  const isAgent = (s) => agents.some((a) => matches(s, a));
  const hasGuard = (r) => r.policies.some((p) => p.address === snap.guard);
  const coversAccount = (r) => r.type === "Default" || (r.type === "CallContract" && r.target === snap.account);
  const reachesAdmin = (r) => coversAccount(r) || (r.type === "CallContract" && r.target === snap.guard);

  for (const r of snap.rules) {
    const agentRule = r.signers.some(isAgent);
    if (agentRule) {
      if (r.type === "Default") {
        add("CRITICAL", "AGENT_IN_DEFAULT_RULE", r.id, "An agent key is in a Default rule: the agent can call any contract, including add_recipient and uninstall/install on recipient-guard.", SRC.req1);
      } else if (r.type === "CallContract" && r.target === snap.guard) {
        add("CRITICAL", "AGENT_IN_GUARD_RULE", r.id, "An agent key is in a CallContract(recipient-guard) rule: the agent can add recipients or reinstall the policy without the delay.", SRC.req1);
      } else if (r.type === "CallContract" && r.target === snap.account) {
        add("CRITICAL", "AGENT_IN_ACCOUNT_RULE", r.id, "An agent key is in a CallContract(account) rule: the agent can change the account's rules and remove recipient-guard.", SRC.req2);
      } else if (!hasGuard(r)) {
        add("HIGH", "AGENT_RULE_WITHOUT_GUARD", r.id, `An agent key is in ${describe(r)} without recipient-guard: the agent can pay anyone and call any function of that target.`, SRC.req6);
      }
      if (r.signers.some((s) => s.kind === "Delegated")) {
        add("MEDIUM", "DELEGATED_SIGNER", r.id, "The agent rule has a Delegated signer; use an External ed25519 key instead.", SRC.req3);
      }
      if (r.signers.length > 1) {
        add("INFO", "MULTIPLE_SIGNERS", r.id, `The agent rule has ${r.signers.length} signers, and each of them may pay.`, SRC.req4);
      }
      const others = r.policies.filter((p) => p.kind !== "recipient-guard");
      if (others.length) {
        add("INFO", "NOT_X402_COMPATIBLE", r.id, `Policies ${others.map((p) => `${p.kind} (${p.address})`).join(", ")} emit events or are unknown, so x402 exact verify fails with event_not_transfer.`, SRC.x402);
      }
      if (expired(r)) {
        add("INFO", "AGENT_RULE_EXPIRED", r.id, `The agent rule expired at ledger ${r.validUntil}.`, "OZ storage.rs:321-322");
      }
      const low = [];
      if (r.ttl.rule !== null && r.ttl.rule < TTL_THRESHOLD) low.push(`ContextRuleData(${r.id}) ${r.ttl.rule}`);
      r.ttl.signers.forEach((t, i) => { if (t !== null && t < TTL_THRESHOLD) low.push(`SignerData(signer ${i}) ${t}`); });
      if (low.length) {
        add("INFO", "LOW_TTL", r.id, `Ledgers left below ${TTL_THRESHOLD}: ${low.join(", ")}; the next use of the rule pays rent to extend them.`, SRC.x402);
      }
    }

    if (hasGuard(r)) {
      if (reachesAdmin(r)) {
        add("HIGH", "GUARD_ON_ADMIN_RULE", r.id, `recipient-guard is on ${describe(r)}: it refuses every non-transfer call there, which can lock the account.`, SRC.req5);
      }
      if (r.ttl.guard !== null && r.ttl.guard < TTL_THRESHOLD) {
        add("INFO", "LOW_TTL", r.id, `The recipient-guard entry AccountContext(account, ${r.id}) has ${r.ttl.guard} ledgers left (below ${TTL_THRESHOLD}); the next payment pays rent to extend it.`, SRC.x402);
      }
      if (r.guard?.installed === false) {
        add("INFO", "GUARD_NOT_INSTALLED", r.id, "recipient-guard is in the rule's policies but has no data for it (NotInstalled), so every payment fails.", SRC.guardData);
      } else if (r.guard?.installed) {
        if (r.guard.delay < minDelay) {
          add("MEDIUM", "SHORT_DELAY", r.id, `The delay is ${r.guard.delay} ledgers, below the minimum of ${minDelay}.`, SRC.delay);
        }
        const list = r.guard.recipients.map((x) => `${x.address}${x.id === null ? "" : `:${x.id}`} ${snap.latestLedger >= x.activeFrom ? "Active" : `Pending(${x.activeFrom})`}`);
        add("INFO", "RECIPIENTS", r.id, `Recipients (delay ${r.guard.delay}): ${list.join(", ") || "none"}.`, SRC.views);
      }
    }

    if (r.policies.length && !r.policies.some((p) => SIGNER_CHECKING.has(p.kind))) {
      add("MEDIUM", "UNCHECKED_SIGNERS", r.id, "The rule has policies, but none of them checks signers; the account then does not require signatures either.", SRC.emptySigners);
    }
    if (owners.length && reachesAdmin(r) && r.signers.some((s) => !owners.some((o) => matches(s, o)))) {
      add("HIGH", "OWNER_RULE_HAS_FOREIGN_SIGNER", r.id, `${describe(r)} has a signer that is not an owner key.`, SRC.req1);
    }
  }

  if (!owners.length) {
    add("INFO", "OWNER_NOT_CHECKED", null, "No --owner given: requirement 1 (only owner signers in rules that reach recipient-guard or the account) is not checked.", SRC.req1);
  }
  const admin = snap.rules.filter((r) => coversAccount(r) && !expired(r) && r.signers.length && !r.signers.some(isAgent));
  if (!admin.length) {
    add("MEDIUM", "NO_ADMIN_RULE", null, "No valid Default or CallContract(account) rule with owner signers: nobody can change the account's rules.", SRC.lockout);
  } else if (admin.every((r) => r.validUntil !== null && r.validUntil - snap.latestLedger < EXPIRY_WARNING)) {
    add("MEDIUM", "ADMIN_RULE_EXPIRES_SOON", null, `Every admin rule expires within ${EXPIRY_WARNING} ledgers (rules ${admin.map((r) => `${r.id}@${r.validUntil}`).join(", ")}).`, SRC.lockout);
  }
  for (const a of agents) {
    if (!snap.rules.some((r) => r.signers.some((s) => matches(s, a)))) {
      add("INFO", "AGENT_NOT_FOUND", null, `Agent key ${short(a.key)} is in no rule.`, "-");
    }
  }

  return findings.sort((x, y) => ORDER.indexOf(x.severity) - ORDER.indexOf(y.severity) || (x.ruleId ?? -1) - (y.ruleId ?? -1));
}

export const exitCode = (findings) => (findings.some((f) => f.severity === "CRITICAL" || f.severity === "HIGH") ? 1 : 0);

// Rule IDs are never reused (OZ Re-Audit H-01), so removed rules leave gaps below NextId.
export async function enumerateRules(nextId, count, fetchRule) {
  const rules = [];
  for (let id = 0; id < nextId; id++) {
    const r = await fetchRule(id);
    if (r) rules.push(r);
  }
  if (rules.length !== count) {
    throw new Error(`found ${rules.length} rules below NextId ${nextId}, but get_context_rules_count is ${count}`);
  }
  return rules;
}
