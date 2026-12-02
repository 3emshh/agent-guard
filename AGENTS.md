# Agent instructions

This is a Stellar smart-contract workspace (Soroban). Each contract is a workspace member under `contracts/<name>/`.

## Layout

- `Cargo.toml`: workspace root; contract crates inherit `soroban-sdk` from here
- `contracts/recipient-guard/`: the only contract (package `recipient-guard`, WASM `recipient_guard.wasm`)
- `contracts/<name>/src/lib.rs`: crate root (`#![no_std]`); recipient-guard keeps its code in `contract.rs`, `errors.rs`, `events.rs` and `types.rs`
- `contracts/<name>/src/test/`: host-side tests (`mod.rs` plus one file per area; smart-account tests in `integration/`)

## Build

From the workspace root:

```sh
stellar contract build
```

That compiles every `cdylib` member to WASM. Artifacts land in `target/wasm32v1-none/release/*.wasm`. Build one crate with `stellar contract build --package recipient-guard`. The WASM file name uses an underscore: `recipient_guard.wasm`.

Do not substitute this with `cargo build --target wasm32v1-none`. `stellar contract build` applies the flags and metadata the network expects.

The `wasm32v1-none` Rust target must be installed (`rustup target add wasm32v1-none`). `soroban-sdk` 28.0.0 sets `rust-version = "1.91.0"`, so Rust 1.91 or newer is required.

## Test

Host tests run with the normal Cargo test harness (not on-chain):

```sh
cargo test
```

A single crate: `cargo test -p recipient-guard`.

## Deploy and invoke

Testnet only. The full flow (keys, upload, deploying the policy and an OpenZeppelin smart account, setting up rules) is in [scripts/testnet/README.md](scripts/testnet/README.md).

`stellar contract invoke --id <id> --network testnet --source-account <identity> -- -h` prints the generated CLI for the deployed contract.

## Further reading

- https://developers.stellar.org/docs/build/smart-contracts/overview
- https://github.com/stellar/soroban-examples
