import { Head } from 'openrust-inertia-react';

type WelcomeProps = {
    name: string;
    locale: string;
    direction: 'ltr' | 'rtl';
    heading: string;
    description: string;
    read: string;
    documentation: string;
    documentationUrl: string;
    explore: string;
    source: string;
    sourceUrl: string;
    deployment: string;
    deploymentUrl: string;
    frameworkVersion: string;
};

export default function Welcome(props: WelcomeProps) {
    return (
        <main className="welcome welcome-home" lang={props.locale} dir={props.direction}>
            <Head title={props.name} />
            <div className="welcome-card">
                <div className="welcome-content">
                    <p className="brand">{props.name}</p>
                    <h1>{props.heading}</h1>
                    <p>{props.description}</p>
                    <ul className="welcome-links">
                        <li>
                            {props.read} <a href={props.documentationUrl}>{props.documentation}</a>
                        </li>
                        <li>
                            {props.explore} <a href={props.sourceUrl}>{props.source}</a>
                        </li>
                    </ul>
                    <a className="welcome-deployment" href={props.deploymentUrl}>
                        {props.deployment}
                    </a>
                </div>
                <div className="welcome-artwork">
                    <span className="welcome-wordmark" aria-hidden="true">Rust</span>
                    <bdi className="welcome-version">v{props.frameworkVersion}</bdi>
                </div>
            </div>
        </main>
    );
}
