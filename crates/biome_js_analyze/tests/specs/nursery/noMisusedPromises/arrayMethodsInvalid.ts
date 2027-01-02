export function includesName(names: string[]): boolean {
  return names.some(async (name) => name === 'Ada');
}

export function findNameIndex(names: string[]): number {
  return names.findIndex(async (name) => name === 'Ada');
}

export function checkReadonlyArray(names: ReadonlyArray<string>): void {
  names.filter(async (name) => name === 'Ada');
  names.find(async (name) => name === 'Ada');
  names.every(async (name) => name === 'Ada');
  names.some(async (name) => name === 'Ada');
  names.findIndex(async (name) => name === 'Ada');
  names.forEach(async (name) => {
    await Promise.resolve(name);
  });
}
