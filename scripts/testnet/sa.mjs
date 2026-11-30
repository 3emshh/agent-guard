// Testnet only. Calls contracts as an OpenZeppelin v0.8.0 smart account,
// signed by an External ed25519 signer over the AuthDigestPreimage.
//
//   node sa.mjs add-agent-rule
//   node sa.mjs add-guard <delay_ledgers> <recipient>...
//   node sa.mjs add-recipient <recipient>
//   node sa.mjs pay <to> <stroops>
//
// <recipient> is `ADDRESS` (id None) or `ADDRESS:ID` (id Some(ID)).
// Without --send, every command only simulates (nothing reaches the network).
// Secrets come from the Stellar CLI keystore and are never printed.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import {
  rpc, xdr, Address, Keypair, Operation, TransactionBuilder, Networks, BASE_FEE,
  StrKey, authorizeEntry, hash, nativeToScVal, scValToNative,
} from "@stellar/stellar-sdk";

const RPC_URL = "https://soroban-testnet.stellar.org";
const PASSPHRASE = "Test SDF Network ; September 2015";
if (Networks.TESTNET !== PASSPHRASE) throw new Error("not the testnet passphrase");
const EXPLORER = "https://stellar.expert/explorer/testnet/tx/";
const ADMIN_RULE = 0; // Default rule created by the account constructor

const server = new rpc.Server(RPC_URL);
// Public contract IDs only: { account, verifier, threshold, guard, sac, agentRule }
const D = JSON.parse(readFileSync(new URL("./deployment.json", import.meta.url), "utf8"));
const SEND = process.argv.includes("--send");
const [cmd, ...rest] = process.argv.slice(2).filter((a) => a !== "--send");

const cli = (...a) => execFileSync("stellar", a, { encoding: "utf8" }).trim();
const keypair = (name) => Keypair.fromSecret(cli("keys", "secret", name));
const pubkey = (name) => StrKey.decodeEd25519PublicKey(cli("keys", "address", name));

// ScVal helpers. A #[contracttype] struct is a map with symbol keys in sorted order.
const sym = (s) => xdr.ScVal.scvSymbol(s);
const addr = (a) => new Address(a).toScVal();
const u32 = (n) => xdr.ScVal.scvU32(n);
const vec = (...v) => xdr.ScVal.scvVec(v);
const map = (pairs) => xdr.ScVal.scvMap(pairs.map(([key, val]) => new xdr.ScMapEntry({ key, val })));
const struct = (o) => map(Object.keys(o).sort().map((k) => [sym(k), o[k]]));
const signer = (rawPub) => vec(sym("External"), addr(D.verifier), xdr.ScVal.scvBytes(rawPub));
const recipient = (spec) => {
  const [a, id] = spec.split(":");
  return struct({ address: addr(a), id: id === undefined ? xdr.ScVal.scvVoid() : xdr.ScVal.scvU64(BigInt(id)) });
};

function failOnError(sim, label) {
  if (!rpc.Api.isSimulationError(sim)) return;
  const codes = [...new Set(sim.error.match(/Error\([A-Za-z]+, #?\w+\)/g) ?? [])];
  console.log(`${label}: SIMULATION FAILED`);
  console.log(`  errors: ${codes.join(", ") || "(none parsed)"}`);
  console.log(`  ${sim.error.split("\n")[0].slice(0, 300)}`);
  // __check_auth failures surface as Error(Auth, InvalidAction); the contract code is only in the diagnostic events.
  const seen = new Set();
  for (const ev of sim.events) {
    const { contractId, body } = ev.toXdrObject().event;
    const [topic, err] = body.v0.topics;
    if (String(topic?.sym) !== "error" || err?.error?.contractCode === undefined || !contractId) continue;
    const line = `  diagnostic: ${StrKey.encodeContract(contractId)} Error(Contract, #${err.error.contractCode})`;
    if (!seen.has(line)) console.log(line), seen.add(line);
  }
  process.exit(1);
}

async function build(source, op) {
  return new TransactionBuilder(await server.getAccount(source.publicKey()), {
    fee: BASE_FEE, networkPassphrase: PASSPHRASE,
  }).addOperation(op).setTimeout(120).build();
}

async function invokeAsAccount(signerName, ruleId, contract, fn, args) {
  const kp = keypair(signerName);
  const source = keypair("deployer");
  const op = (auth) => Operation.invokeContractFunction({ contract, function: fn, args, auth });

  // 1. Record mode: which authorization does the host ask from the account?
  const rec = await server.simulateTransaction(await build(source, op()), undefined, "record");
  failOnError(rec, "record");
  const entries = rec.result.auth;
  // shortcut: exactly one auth entry with one context (no sub-invocations); extend context_rule_ids for nested auth.
  if (entries.length !== 1 || entries[0].rootInvocation.subInvocations.length !== 0) {
    throw new Error(`expected 1 auth entry without sub-invocations, got ${entries.length}`);
  }
  const ruleIds = vec(u32(ruleId));

  // 2. Sign: the SDK hands us the host's signature_payload (v1 or v2/CAP-71 preimage).
  const signed = await authorizeEntry(entries[0], async (_preimage, payload) => {
    const digest = hash(struct({
      account: addr(D.account),
      context_rule_ids: ruleIds,
      signature_payload: xdr.ScVal.scvBytes(payload),
    }).toXdr());
    return {
      signatureScVal: struct({
        context_rule_ids: ruleIds,
        signers: map([[signer(kp.rawPublicKey()), xdr.ScVal.scvBytes(kp.sign(digest))]]),
      }),
    };
  }, rec.latestLedger + 60, PASSPHRASE, D.account);

  // 3. Enforce mode: runs the real __check_auth and all policies of the rule.
  const tx = await build(source, op([signed]));
  const sim = await server.simulateTransaction(tx, undefined, "enforce");
  failOnError(sim, "enforce");
  console.log(`enforce: ok, ${fn} returns ${JSON.stringify(scValToNative(sim.result.retval), (_, v) => (typeof v === "bigint" ? v.toString() : v instanceof Uint8Array ? Buffer.from(v).toString("hex") : v))}`);
  if (!SEND) return console.log("(simulation only; add --send to submit)");

  // 4. Submit.
  const ready = rpc.assembleTransaction(tx, sim).build();
  ready.sign(source);
  const sent = await server.sendTransaction(ready);
  if (sent.status !== "PENDING") throw new Error(`send: ${sent.status} ${JSON.stringify(sent.errorResult ?? "")}`);
  const res = await server.pollTransaction(sent.hash, { attempts: 30 });
  console.log(`tx ${res.status}: ${EXPLORER}${sent.hash}`);
  if (res.status !== "SUCCESS") process.exit(1);
}

async function balance(a) {
  const base = StrKey.isValidMuxedContract(a) ? StrKey.encodeContract(StrKey.decodeMuxedContract(a).subarray(0, 32))
    : a.startsWith("M") ? StrKey.encodeEd25519PublicKey(StrKey.decodeMed25519PublicKey(a).subarray(0, 32)) : a;
  const op = Operation.invokeContractFunction({ contract: D.sac, function: "balance", args: [addr(base)] });
  const sim = await server.simulateTransaction(await build(keypair("deployer"), op));
  failOnError(sim, "balance");
  return scValToNative(sim.result.retval);
}

switch (cmd) {
  case "add-agent-rule":
    await invokeAsAccount("owner", ADMIN_RULE, D.account, "add_context_rule", [
      vec(sym("CallContract"), addr(D.sac)),
      xdr.ScVal.scvString("agent"),
      xdr.ScVal.scvVoid(),
      vec(signer(pubkey("agent"))),
      map([[addr(D.threshold), struct({ threshold: u32(1) })]]),
    ]);
    break;
  case "add-guard": {
    const [delay, ...list] = rest;
    await invokeAsAccount("owner", ADMIN_RULE, D.account, "add_policy", [
      u32(D.agentRule), addr(D.guard),
      struct({ delay_ledgers: u32(Number(delay)), recipients: vec(...list.map(recipient)) }),
    ]);
    break;
  }
  case "add-recipient":
    await invokeAsAccount("owner", ADMIN_RULE, D.guard, "add_recipient", [
      addr(D.account), u32(D.agentRule), recipient(rest[0]),
    ]);
    break;
  case "pay": {
    const [to, stroops] = rest;
    const amount = BigInt(stroops);
    const before = [await balance(D.account), await balance(to)];
    console.log(`before: account ${before[0]}, to ${before[1]}`);
    await invokeAsAccount("agent", D.agentRule, D.sac, "transfer", [
      addr(D.account), addr(to), nativeToScVal(amount, { type: "i128" }),
    ]);
    if (!SEND) break;
    const after = [await balance(D.account), await balance(to)];
    console.log(`after:  account ${after[0]}, to ${after[1]}`);
    // Self-check: the recipient gained exactly `amount`, and the account paid it (fees are paid by deployer).
    if (after[1] - before[1] !== amount || before[0] - after[0] !== amount) throw new Error("balance delta mismatch");
    console.log("balance check: ok");
    break;
  }
  default:
    console.log("usage: node sa.mjs add-agent-rule | add-guard <delay> <recipient>... | add-recipient <recipient> | pay <to> <stroops> [--send]");
    process.exit(2);
}
