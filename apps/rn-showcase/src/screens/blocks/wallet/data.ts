import type { BlockIconName } from '../../../components/BlockIcon';

export const cards = [
  { id: 'titanium', name: 'Everyday', last4: '4821', expires: '09/29', kind: 'Debit' },
  { id: 'weave', name: 'Travel', last4: '7730', expires: '02/28', kind: 'Credit' },
  { id: 'aurora', name: 'Shared', last4: '1094', expires: '11/27', kind: 'Debit' },
  { id: 'guilloche', name: 'Online', last4: '5562', expires: '06/26', kind: 'Virtual' },
] as const;

export const actions: readonly [BlockIconName, string][] = [
  ['plus', 'Add'],
  ['arrow-up-right', 'Send'],
  ['arrow-down-left', 'Request'],
  ['ellipsis', 'More'],
];

export const spending = [
  { id: 'food', label: 'Food & drink', amount: 412, color: 'wl-c-food' },
  { id: 'travel', label: 'Transport', amount: 236, color: 'wl-c-travel' },
  { id: 'shop', label: 'Shopping', amount: 318, color: 'wl-c-shop' },
  { id: 'home', label: 'Home', amount: 540, color: 'wl-c-home' },
  { id: 'other', label: 'Other', amount: 94, color: 'wl-c-other' },
];

export const categoryIconColor: Record<string, string> = {
  'wl-c-food': '#d97706',
  'wl-c-travel': '#2563eb',
  'wl-c-shop': '#db2777',
  'wl-c-home': '#059669',
  'wl-c-other': '#64748b',
  'wl-c-in': '#16a34a',
};

export const transactions: {
  name: string;
  detail: string;
  amount: number;
  icon: BlockIconName;
  color: string;
}[] = [
  { name: 'Corner Café', detail: 'Food & drink · 8:42', amount: -4.8, icon: 'coffee', color: 'wl-c-food' },
  { name: 'City Rail', detail: 'Transport · 8:05', amount: -2.6, icon: 'train-front', color: 'wl-c-travel' },
  { name: 'Salary', detail: 'Income · Yesterday', amount: 2850, icon: 'arrow-down-left', color: 'wl-c-in' },
  { name: 'Market Hall', detail: 'Food & drink · Yesterday', amount: -38.15, icon: 'utensils', color: 'wl-c-food' },
  { name: 'Northside Books', detail: 'Shopping · Tue', amount: -24.9, icon: 'book-open', color: 'wl-c-shop' },
  { name: 'Car share', detail: 'Transport · Mon', amount: -17.4, icon: 'car', color: 'wl-c-travel' },
  { name: 'Hardware store', detail: 'Home · Mon', amount: -61.2, icon: 'shopping-bag', color: 'wl-c-home' },
];

export const money = (n: number) => {
  const [whole, cents] = Math.abs(n).toFixed(2).split('.');
  return `${n < 0 ? '−' : '+'}€${whole!.replace(/\B(?=(\d{3})+(?!\d))/g, ',')}.${cents!}`;
};
