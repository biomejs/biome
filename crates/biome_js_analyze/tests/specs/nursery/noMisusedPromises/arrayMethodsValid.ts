/* should not generate diagnostics */

class CustomCollection {
  some(_predicate: (item: string) => Promise<boolean>): boolean {
    return false;
  }
  findIndex(_predicate: (item: string) => Promise<boolean>): number {
    return -1;
  }
}

const custom = new CustomCollection();
custom.some(async (item) => item === 'Ada');
custom.findIndex(async (item) => item === 'Ada');

export function mapReadonly(names: ReadonlyArray<string>): Promise<boolean>[] {
  return names.map(async (name) => name === 'Ada');
}
