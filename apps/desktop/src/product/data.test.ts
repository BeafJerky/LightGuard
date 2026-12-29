import { describe, expect, it } from 'vitest';
import { formatRate } from './data';

describe('formatRate', () => {
  it('shows low traffic in KB/s and larger traffic in MB/s', () => {
    expect(formatRate(0)).toBe('0 KB/s');
    expect(formatRate(0.002)).toBe('2.0 KB/s');
    expect(formatRate(0.05)).toBe('51 KB/s');
    expect(formatRate(1.234)).toBe('1.2 MB/s');
  });
});
