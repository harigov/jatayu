// What the open page has a play and pause button of its own for, so that the
// strip over a phone's bar does not offer a second one (`PhoneStrip`).

import type { ContentRef } from '../../lib/types'

export const onScreen = $state<{ what: ContentRef | null }>({ what: null })
