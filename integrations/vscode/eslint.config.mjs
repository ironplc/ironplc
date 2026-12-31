import typescriptEslint from "@typescript-eslint/eslint-plugin";
import stylistic from '@stylistic/eslint-plugin'
import tsParser from "@typescript-eslint/parser";

export default [
    {
        files: [
            "**/*.ts"
        ]
    },
    {
        // scripts/generate-problems.js writes src/problems.ts, so a style error in
        // it has nowhere to be fixed.
        ignores: ["**/out", "**/dist", "**/*.d.ts", "src/problems.ts"],
    },
    stylistic.configs.customize({
        // the following options are the default values
        indent: 2,
        quotes: 'single',
        semi: true,
        jsx: true
    }),
    {
        plugins: {
            "@typescript-eslint": typescriptEslint,
        },

        languageOptions: {
            parser: tsParser,
            ecmaVersion: 6,
            sourceType: "module",
        },

        rules: {
            "@typescript-eslint/naming-convention": "warn",
            curly: "warn",
            eqeqeq: "warn",
            "no-throw-literal": "warn",
            // Code scanning reports this too, but only after a push. It takes a
            // handler that is written in place and compares the origin.
            "no-restricted-syntax": ["error", {
                selector: ":matches("
                    + "CallExpression[arguments.0.value='message']:matches([callee.name='addEventListener'], [callee.property.name='addEventListener']), "
                    + "AssignmentExpression[left.property.name='onmessage']"
                    + "):not(:has(BinaryExpression > MemberExpression[property.name='origin']))",
                message: "Compare event.origin in the handler, so that it takes no messages from other origins.",
            }],
        },
    }
];