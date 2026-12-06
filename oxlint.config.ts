import cloudflare from '@cloudflare/oxlint-config';
import { defineConfig } from 'oxlint';

export default defineConfig({
  extends: [cloudflare],
  env: cloudflare.env,
  ignorePatterns: cloudflare.ignorePatterns,
  overrides: [
    {
      files: ['tools/branding/export.mjs'],
      // The CLI exporter prints a completion message for its operator.
      rules: {
        'no-console': 'off',
        // Building assets independently keeps the existing pre-20.11 Node compatibility.
        'unicorn/prefer-import-meta-properties': 'off',
      },
    },
  ],
});
