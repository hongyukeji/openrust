import { Head } from '@inertiajs/react';

type WelcomeProps = {
    name: string;
    locale: string;
    heading: string;
    description: string;
    documentation: string;
    documentationUrl: string;
};

export default function Welcome(props: WelcomeProps) {
    return (
        <main className="welcome" lang={props.locale}>
            <Head title={props.name} />
            <p className="brand">{props.name}</p>
            <h1>{props.heading}</h1>
            <p>{props.description}</p>
            <a href={props.documentationUrl}>{props.documentation}</a>
        </main>
    );
}
