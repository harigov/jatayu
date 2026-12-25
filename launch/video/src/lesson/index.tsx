// The lessons' own entry: the film's (`src/index.ts`) needs its shots on disk
// before it can even be bundled.
import React from 'react'
import { Composition, registerRoot } from 'remotion'
import { Lesson, lessonMetadata } from './Lesson'

const Root: React.FC = () => (
  <Composition id="Lesson" component={Lesson} calculateMetadata={lessonMetadata} durationInFrames={300} fps={30} width={1920} height={1080} defaultProps={{ id: 'mail' }} />
)
registerRoot(Root)
