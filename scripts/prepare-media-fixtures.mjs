import { writeFile } from 'node:fs/promises'
import path from 'node:path'

// Deterministic PCM tones for protocol/export tests, not synthesized speech.
// Keep generated audio out of Git and never replace an existing fixture.
export async function prepareMediaFixtures(root) {
  const sampleRate = 8000
  for (const [name, frequency, seconds] of [
    ['voice.wav', 440, 1],
    ['music.wav', 220, 2],
  ]) {
    const samples = sampleRate * seconds
    const wav = Buffer.alloc(44 + samples * 2)
    wav.write('RIFF', 0)
    wav.writeUInt32LE(wav.length - 8, 4)
    wav.write('WAVEfmt ', 8)
    wav.writeUInt32LE(16, 16)
    wav.writeUInt16LE(1, 20)
    wav.writeUInt16LE(1, 22)
    wav.writeUInt32LE(sampleRate, 24)
    wav.writeUInt32LE(sampleRate * 2, 28)
    wav.writeUInt16LE(2, 32)
    wav.writeUInt16LE(16, 34)
    wav.write('data', 36)
    wav.writeUInt32LE(samples * 2, 40)
    for (let i = 0; i < samples; i++)
      wav.writeInt16LE(
        Math.round(8192 * Math.sin((2 * Math.PI * frequency * i) / sampleRate)),
        44 + i * 2,
      )
    try {
      await writeFile(path.join(root, 'tests/fixtures', name), wav, {
        flag: 'wx',
      })
    } catch (error) {
      if (error.code !== 'EEXIST') throw error
    }
  }
}
