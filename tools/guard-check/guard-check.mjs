#!/usr/bin/env node
// Read-only check of an OpenZeppelin v0.8.0 smart account for an AI agent with recipient-guard.
// Reads through RPC simulation and getLedgerEntries only. Needs no keys, sends no transaction.
//
//   node guard-check.mjs --account C… --guard C… --agent <hex|G…> [--agent …] [--owner <hex|G…> …]
//                        [--min-delay 17280] [--network testnet] [--json]
import { parseArgs } from "node:util";
import {
  rpc, xdr, Address, Account, Operation, TransactionBuilder, Networks, BASE_FEE, StrKey,
  scValToNative, contract,
} from "@stellar/stellar-sdk";
import { check, enumerateRules, exitCode } from "./check.mjs";

// shortcut: testnet only (CLAUDE.md: no mainnet yet); add an entry here when that changes.
const NETWORKS = { testnet: { rpcUrl: "https://soroban-testnet.stellar.org", passphrase: Networks.TESTNET } };
const CONTEXT_RULE_NOT_FOUND = 3000; // OZ SmartAccountError (mod.rs:590)
const NOT_INSTALLED = 3900; // RecipientGuardError (SPEC §5)

function usage(msg) {
  if (msg) console.error(`error: ${msg}`);
  console.error("usage: node guard-check.mjs --account C… --guard C… --agent <hex|G…> [--agent …] [--owner <hex|G…> …] [--min-delay 17280] [--network testnet] [--json]");
  process.exit(2);
}

// A key is a 32-byte ed25519 public key as hex or as a G-address; it matches External(*, key) and Delegated(G…).
function parseKey(s) {
  if (/^[0-9a-f]{64}$/i.test(s)) return { key: s.toLowerCase(), address: StrKey.encodeEd25519PublicKey(Buffer.from(s, "hex")) };
  if (StrKey.isValidEd25519PublicKey(s)) return { key: Buffer.from(StrKey.decodeEd25519PublicKey(s)).toString("hex"), address: s };
  return usage(`not an ed25519 public key (64 hex chars or G…): ${s}`);
}

const { values: arg } = (() => {
  try {
    return parseArgs({
      options: {
        account: { type: "string" }, guard: { type: "string" },
        agent: { type: "string", multiple: true }, owner: { type: "string", multiple: true, default: [] },
        "min-delay": { type: "string", default: "17280" }, network: { type: "string", default: "testnet" },
        json: { type: "boolean", default: false },
      },
    });
  } catch (e) { return usage(e.message); }
})();
if (!arg.account || !StrKey.isValidContract(arg.account)) usage("--account must be a C… address");
if (!arg.guard || !StrKey.isValidContract(arg.guard)) usage("--guard must be a C… address");
if (!arg.agent?.length) usage("give at least one --agent");
const net = NETWORKS[arg.network] ?? usage(`unsupported network ${arg.network} (only testnet)`);
const minDelay = Number(arg["min-delay"]);
if (!Number.isInteger(minDelay) || minDelay < 0) usage("--min-delay must be a whole number of ledgers");

const server = new rpc.Server(net.rpcUrl);
const sym = (s) => xdr.ScVal.scvSymbol(s);
const addr = (a) => new Address(a).toScVal();
const u32 = (n) => xdr.ScVal.scvU32(n);
const key = (...parts) => xdr.ScVal.scvVec(parts);

// Simulate a read-only call from the null account (as AssembledTransaction does), so no key is needed.
async function call(contractId, fn, args) {
  const tx = new TransactionBuilder(new Account(contract.NULL_ACCOUNT, "0"), { fee: BASE_FEE, networkPassphrase: net.passphrase })
    .addOperation(Operation.invokeContractFunction({ contract: contractId, function: fn, args }))
    .setTimeout(0).build();
  const sim = await server.simulateTransaction(tx);
  if (!rpc.Api.isSimulationError(sim)) return { retval: sim.result.retval };
  const code = sim.error.match(/Error\(Contract, #(\d+)\)/);
  return { code: code ? Number(code[1]) : null, error: sim.error.split("\n")[0] };
}
const must = (res, what) => {
  if (res.error) throw new Error(`${what}: ${res.error}`);
  return res.retval;
};

// Ledgers left for one persistent contract-data entry, or null if it does not exist.
async function ttlLeft(contractId, k, latest) {
  try {
    return (await server.getContractData(contractId, k, rpc.Durability.Persistent)).liveUntilLedgerSeq - latest;
  } catch {
    return null;
  }
}

async function instanceStorage(contractId) {
  const entry = await server.getContractData(contractId, xdr.ScVal.scvLedgerKeyContractInstance(), rpc.Durability.Persistent);
  const storage = entry.val.contractData.val.value.storage ?? [];
  return new Map(storage.map(({ key: k, val }) => [JSON.stringify(scValToNative(k)), scValToNative(val)]));
}

// Policy kind from the function names in its WASM spec (OZ v0.8.0 policies/*.rs).
const kinds = new Map();
async function policyKind(address) {
  if (address === arg.guard) return "recipient-guard";
  if (!kinds.has(address)) {
    let names = [];
    try {
      names = contract.Spec.fromWasm(await server.getContractWasmByContractId(address)).funcs().map((f) => String(f.name));
    } catch { /* not a WASM contract or not readable: unknown */ }
    kinds.set(address, names.includes("get_spending_limit_data") ? "spending_limit"
      : names.includes("get_signer_weights") ? "weighted_threshold"
        : names.includes("get_threshold") ? "simple_threshold" : "unknown");
  }
  return kinds.get(address);
}

const signerOf = ([kind, a, k]) => (kind === "External" ? { kind, verifier: a, key: Buffer.from(k).toString("hex") } : { kind, address: a });

async function readRule(id, latest) {
  const res = await call(arg.account, "get_context_rule", [u32(id)]);
  if (res.code === CONTEXT_RULE_NOT_FOUND) return null;
  const r = scValToNative(must(res, `get_context_rule(${id})`));
  const [type, target] = r.context_type;
  const rule = {
    id, name: r.name, type, target: type === "CallContract" ? target : null,
    signers: r.signers.map(signerOf),
    policies: await Promise.all(r.policies.map(async (p) => ({ address: p, kind: await policyKind(p) }))),
    validUntil: r.valid_until ?? null,
    ttl: {
      rule: await ttlLeft(arg.account, key(sym("ContextRuleData"), u32(id)), latest),
      signers: await Promise.all(r.signer_ids.map((s) => ttlLeft(arg.account, key(sym("SignerData"), u32(s)), latest))),
      guard: null,
    },
    guard: null,
  };
  if (rule.policies.some((p) => p.address === arg.guard)) {
    rule.ttl.guard = await ttlLeft(arg.guard, key(sym("AccountContext"), addr(arg.account), u32(id)), latest);
    const list = await call(arg.guard, "get_recipients", [addr(arg.account), u32(id)]);
    if (list.code === NOT_INSTALLED) rule.guard = { installed: false };
    else {
      // Map<Recipient, u32>: decode by hand, since scValToNative turns struct keys into strings.
      const recipients = must(list, `get_recipients(${id})`).value.map(({ key: k, val }) => {
        const rec = scValToNative(k);
        return { address: rec.address, id: rec.id === null || rec.id === undefined ? null : String(rec.id), activeFrom: scValToNative(val) };
      });
      const delay = scValToNative(must(await call(arg.guard, "get_delay_ledgers", [addr(arg.account), u32(id)]), `get_delay_ledgers(${id})`));
      rule.guard = { installed: true, delay, recipients };
    }
  }
  return rule;
}

try {
  const latestLedger = (await server.getLatestLedger()).sequence;
  const storage = await instanceStorage(arg.account);
  const nextId = storage.get(JSON.stringify(["NextId"])) ?? 0;
  const count = scValToNative(must(await call(arg.account, "get_context_rules_count", []), "get_context_rules_count"));
  const rules = await enumerateRules(nextId, count, (id) => readRule(id, latestLedger));
  const snapshot = { account: arg.account, guard: arg.guard, latestLedger, rules };
  const findings = check(snapshot, { agents: arg.agent.map(parseKey), owners: arg.owner.map(parseKey), minDelay });
  const code = exitCode(findings);

  if (arg.json) {
    console.log(JSON.stringify({ account: arg.account, guard: arg.guard, network: arg.network, latestLedger, nextId, count, rules, findings, exitCode: code }, null, 2));
  } else {
    console.log(`guard-check  account ${arg.account}  network ${arg.network}  ledger ${latestLedger}`);
    console.log(`rules: ${count} (NextId ${nextId})`);
    for (const r of rules) {
      const target = r.target === arg.guard ? "recipient-guard" : r.target === arg.account ? "account" : r.target;
      console.log(`  ${r.id}  ${r.type}${target ? `(${target})` : ""}  "${r.name}"  signers ${r.signers.length}  policies [${r.policies.map((p) => p.kind).join(", ")}]  valid_until ${r.validUntil ?? "-"}`);
    }
    console.log("");
    for (const f of findings) console.log(`${f.severity.padEnd(8)}  ${f.ruleId === null ? "account" : `rule ${f.ruleId}`}  ${f.code}: ${f.message}  [${f.source}]`);
    const n = (s) => findings.filter((f) => f.severity === s).length;
    console.log(`\n${n("CRITICAL")} CRITICAL, ${n("HIGH")} HIGH, ${n("MEDIUM")} MEDIUM, ${n("INFO")} INFO; exit ${code}`);
  }
  process.exit(code);
} catch (e) {
  console.error(`error: ${e.message}`);
  process.exit(2);
}
