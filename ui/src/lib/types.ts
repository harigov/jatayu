// Mirrors the serde representations in `jatayu-core`. Kept hand-written
// rather than generated, because a hand-written type is a place to document
// what the field *means* to the interface. `npm run check:types-drift` compares
// them with the Rust records, so the two cannot come apart unnoticed.
//
// Two conventions hold throughout, so a domain added later reads like the
// ones before it:
//
//   Ids          every `XId` is a `string`, and they are declared together in
//                `types/ids.ts` rather than beside their own records, except
//                where a domain added later keeps its own.
//
//   Closed sets  the *array* is the declaration and the type is derived from
//                it: `export const X = [...] as const`, then
//                `export type T = (typeof X)[number]`. Written the other way
//                round -- a union with an array typed `T[]` beside it -- the
//                two drift, because a member added to the union and forgotten
//                in the array still compiles and the picker it feeds silently
//                loses a row.

// The types themselves are in `types/`, a file for each domain. This file only
// gathers them, so that everything goes on importing from `lib/types`. A name
// is declared in one of those files and no other.

export * from './types/ids'
export * from './types/journal'
export * from './types/purpose'
export * from './types/insights'
export * from './types/tracking'
export * from './types/templates'
export * from './types/briefs'
export * from './types/jobs'
export * from './types/vault'
export * from './types/boards'
export * from './types/places'
export * from './types/models'
export * from './types/errors'
export * from './types/tasks'
export * from './types/calendar'
export * from './types/notices'
export * from './types/changes'
export * from './types/accounts'
export * from './types/mail'
export * from './types/surface'
export * from './types/sharing'
export * from './types/desktop'
export * from './types/library'
export * from './types/web'
export * from './types/backups'
export * from './types/assistant'
export * from './types/proposals'
export * from './types/transfer'
export * from './types/meetings'
export * from './types/voice'
export * from './types/feed'
export * from './types/money'
export * from './types/screentime'
export * from './types/files'
export * from './types/documents'
export * from './types/health'
export * from './types/connections'
export * from './types/learned'
export * from './types/assistant-day'
export * from './types/growth'
export * from './types/setup'
export * from './types/trash'
export * from './types/phone'
export * from './types/practice'
export * from './types/activity'
export * from './types/sittings'
