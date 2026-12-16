import { Head } from 'openrust-inertia-react';

type ErrorProps = {
    error: {
        status: number;
        message: string;
    };
};

export default function ErrorPage({ error }: ErrorProps) {
    return (
        <main className="welcome">
            <Head title={`${error.status} ${error.message}`} />
            <h1>{error.status}</h1>
            <p>{error.message}</p>
        </main>
    );
}
