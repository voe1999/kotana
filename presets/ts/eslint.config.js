import { defineConfig } from "eslint/config";
import tseslint from "typescript-eslint";

export default defineConfig([
  {
    files: ["**/*.{js,mjs,cjs,jsx,ts,mts,cts,tsx}"],
    languageOptions: { parser: tseslint.parser },
    rules: {
      "no-empty": ["error", { allowEmptyCatch: false }],
      "no-useless-catch": "error",
      "preserve-caught-error": "error",
      "no-self-compare": "error",
      "max-lines": ["warn", { max: 500, skipBlankLines: true }],
      "max-lines-per-function": ["warn", { max: 100, skipBlankLines: true, skipComments: true }],
      "max-params": ["warn", 4],
      "no-restricted-syntax": [
        "error",
        {
          selector: "CatchClause > BlockStatement[body.length=0]",
          message: "Never swallow an error: handle it, return it, or let it throw.",
        },
        {
          selector: "MemberExpression[property.name='skip'][object.name=/^(it|test|describe)$/]",
          message: "Never skip a test: fix it or delete it.",
        },
        {
          selector: "MemberExpression[property.name='only'][object.name=/^(it|test|describe)$/]",
          message: "Focused tests hide the rest of the suite.",
        },
      ],
    },
  },
  {
    files: ["**/*.{ts,mts,cts,tsx}"],
    languageOptions: { parserOptions: { projectService: true } },
    plugins: { "@typescript-eslint": tseslint.plugin },
    rules: {
      "@typescript-eslint/no-floating-promises": "error",
      "@typescript-eslint/no-misused-promises": "error",
      "@typescript-eslint/only-throw-error": "error",
      "@typescript-eslint/switch-exhaustiveness-check": "error",
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/no-deprecated": "warn",
      "@typescript-eslint/ban-ts-comment": ["error", { "ts-expect-error": "allow-with-description" }],
    },
  },
]);
