#!/usr/bin/env bash
set -euo pipefail

# Simple testnet deploy helper for Guardrail
# Prerequisites: stellar-cli configured with a funded testnet identity

NETWORK="${NETWORK:-testnet}"
SOURCE="${SOURCE:-default}"
WASM="contracts/guardrail/target/wasm32-unknown-unknown/release/guardrail.wasm"

echo "Building contract..."
cd "$(dirname "$0")/.."
stellar contract build

if [ ! -f "$WASM" ]; then
  # Fallback path used by some stellar-cli versions
  WASM=$(find . -name "guardrail.wasm" | head -1)
fi

echo "Deploying $WASM to $NETWORK..."
CONTRACT_ID=$(stellar contract deploy \
  --wasm "$WASM" \
  --source "$SOURCE" \
  --network "$NETWORK" \
  --salt "$(date +%s)")

echo ""
echo "Deployed Guardrail"
echo "Contract ID: $CONTRACT_ID"
echo ""
echo "Next: initialize the contract, e.g."
echo "  stellar contract invoke --id $CONTRACT_ID --source $SOURCE --network $NETWORK -- initialize \\"
echo "    --owner <G...> --guardian <G...> --agent <G...> --token <C...> \\"
echo "    --per_tx_cap 1000000000 --daily_cap 10000000000 --timelock_seconds 86400"
