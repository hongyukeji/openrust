import { Page, PageProps, SharedPageProps } from 'openrust-inertia-core';
export default function usePage<TPageProps extends PageProps = PageProps>(): Page<TPageProps & SharedPageProps>;
