import type { Found } from './api';

/** Kept outside the page so coming back from an item shows the same results. */
export const found = $state({
  section: 'live', text: '', hires: false, sort: 'popular', page: 1, total: 0, items: [] as Found[],
  loaded: false, loading: false, error: '',
});
