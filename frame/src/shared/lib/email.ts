const SIMPLE_ADDRESS = /^[^\s@<>(),;:"[\]\\]+@[^\s@<>(),;:"[\]\\]+\.[^\s@<>(),;:"[\]\\]+$/u;

/** A plain `name@host.tld` address of a sane length. */
export const isEmailAddress = (value: string) => value.length <= 254 && SIMPLE_ADDRESS.test(value);
