// Names for a feature and its messages, shared by scripts/proto and scripts/feature.

/** What went wrong, in words for whoever typed the command. */
export class Stop extends Error {
  constructor(message, code = 1) {
    super(message);
    this.code = code;
  }
}

/** Words that can't name a Rust module or a Kotlin package. */
export const RESERVED = new Set(
  ('as async await break class const continue crate do dyn else enum extern false final fn for fun gen if impl in ' +
    'interface is let loop macro match mod move mut null object override package priv pub ref return self static ' +
    'struct super this throw trait true try type typealias typeof unsafe unsized use val var virtual when where ' +
    'while yield abstract become box').split(' '),
);

export const isName = (text) => /^[a-z][a-z0-9]*(_[a-z0-9]+)*$/.test(text ?? '');

/** `order_items` becomes `OrderItems`. */
export const pascal = (name) => name.split('_').map((word) => word[0].toUpperCase() + word.slice(1)).join('');

/** `orders` becomes `Order`. Where there is no other word for one, `staff` becomes `StaffItem`. */
export function singular(service) {
  const one = service
    .replace(/ies$/, 'y')
    .replace(/(ss|x|ch|sh|tus|bus)es$/, '$1')
    .replace(/([^sui])s$/, '$1');
  return one === service ? `${service}Item` : one;
}
