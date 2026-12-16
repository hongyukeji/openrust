import { fileURLToPath } from 'node:url';

export const server = {
    host: 'localhost',
    watch: {
        ignored: ['storage', 'target'].map((directory) =>
            `${fileURLToPath(new URL(directory, import.meta.url)).replaceAll('\\', '/')}/**`,
        ),
    },
};
