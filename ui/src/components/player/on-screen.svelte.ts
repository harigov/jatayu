// What the strip over a phone's bar has to know of the open page (`PhoneStrip`):
// `what` it has a play and pause button of its own for, so that there are not
// two, and whether it has `tools` along its foot, which the strip would lie on.

import type { ContentRef } from '../../lib/types'

export const onScreen = $state<{ what: ContentRef | null; tools: boolean }>({
  what: null,
  tools: false,
})
