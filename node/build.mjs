// Bundles and minifies the TypeScript into dist/. The native module (native/) stays outside the bundle.
import { build } from "esbuild";

await build({
  entryPoints: ["ts/index.ts", "ts/wire.ts"],
  outdir: "dist",
  bundle: true,
  splitting: true,
  format: "esm",
  platform: "node",
  target: "node22",
  minify: true,
  keepNames: true,
  external: ["../native/index.js"],
});
