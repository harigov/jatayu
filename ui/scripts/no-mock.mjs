// A build plugin: fails a release build that would ship the mock backend.
//
// The mock is sample data and a stand-in for every command. It is reached only
// through imports a release build is meant to drop, and the bundler says
// nothing when it cannot: one `else` it could not see through shipped three
// quarters of a megabyte of it. A window that quietly served sample entries
// would look like a lost journal.

const MOCK = /\/src\/(lib\/mock\/|panel\/mock\.ts)/

/** @returns {import('vite').Plugin} */
export function noMock() {
  return {
    name: 'no-mock',
    apply: 'build',
    generateBundle(_options, bundle) {
      const shipped = Object.values(bundle)
        .flatMap((chunk) => (chunk.type === 'chunk' ? Object.entries(chunk.modules) : []))
        .filter(([id, module]) => MOCK.test(id) && module.renderedLength > 0)
        .map(([id]) => id.slice(id.indexOf('/src/') + 1))
      if (shipped.length > 0) {
        this.error(
          `The mock backend would ship in this build: ${shipped.join(', ')}. ` +
            'Import it only inside `if (import.meta.env.DEV)` or `if (MOCK)`.',
        )
      }
    },
  }
}
