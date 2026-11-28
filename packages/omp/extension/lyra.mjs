// OMP adapter for Lyra. The conductor lives in the standalone `lyra` CLI; this module exposes
// /lyra to humans and the typed Lyra tools to the lead agent. Workers use the separate worker
// extension and never call this CLI.

import { LyraClient } from "../lib/lyra-cli.mjs";
import { registerLyraTools } from "../lib/lyra-tools.mjs";

const USAGE =
  "/lyra status | start --max 2 | monitor | wait | report | stop | close | gate show|resolve | graph | upgrade";

function splitArgs(value) {
  const args = [];
  let current = "";
  let quote = "";
  for (const char of String(value ?? "")) {
    if (quote) {
      if (char === quote) quote = "";
      else current += char;
    } else if (char === '"' || char === "'") {
      quote = char;
    } else if (/\s/.test(char)) {
      if (current) {
        args.push(current);
        current = "";
      }
    } else {
      current += char;
    }
  }
  if (current) args.push(current);
  return args;
}

export default function lyraOmpExtension(pi) {
  pi.setLabel("Lyra");

  const client = new LyraClient({
    bin: process.env.LYRA_BIN?.trim() || "lyra",
  });

  registerLyraTools(pi, client);

  pi.registerCommand("lyra", {
    description: "Run the Lyra conductor CLI directly (human/debug escape hatch; agents use lyra_* tools)",
    handler: async (args, ctx) => {
      const argv = splitArgs(args);
      if (argv.length === 0) {
        ctx.ui?.notify?.(USAGE, "info");
        return;
      }
      try {
        const output = await client.text(argv, { cwd: ctx?.cwd });
        ctx.ui?.notify?.(output || `lyra ${argv.join(" ")} completed`, "info");
      } catch (error) {
        const message = `${error.code ? `${error.code}: ` : ""}${error.message}`;
        ctx.ui?.notify?.(message, "error");
      }
    },
  });
}
