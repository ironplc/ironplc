import typescriptEslint from "@typescript-eslint/eslint-plugin";
import stylistic from '@stylistic/eslint-plugin'
import tsParser from "@typescript-eslint/parser";

// The names in the language server's answers that are not in camel case. They
// have to stay, because the extension and the compiler are installed separately
// and an older version of one has to understand the other.
const serverNames = ["total_scans", "type_name"];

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
            "@typescript-eslint/naming-convention": [
                "warn",
                ...typescriptEslint.rules["naming-convention"].defaultOptions,
                {
                    selector: ["typeProperty", "objectLiteralProperty"],
                    filter: { regex: `^(${serverNames.join("|")})$`, match: true },
                    format: null,
                },
            ],
            curly: "warn",
            eqeqeq: "warn",
            "no-throw-literal": "warn",
        },
    }
];