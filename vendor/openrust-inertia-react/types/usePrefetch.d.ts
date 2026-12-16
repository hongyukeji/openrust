import { VisitOptions } from 'openrust-inertia-core';
export default function usePrefetch(options?: VisitOptions): {
    lastUpdatedAt: number | null;
    isPrefetching: boolean;
    isPrefetched: boolean;
    flush: () => void;
};
