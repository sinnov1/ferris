# ferris
A discord bot written in rust

### Requirements
Music playback (`/play`) needs [yt-dlp](https://github.com/yt-dlp/yt-dlp) installed and on your `PATH`.

### Music commands
- `/play <url>`: play a YouTube link, or add it to the queue (joins your voice channel if needed)
- `/pause`, `/resume`: pause or resume the current track
- `/skip`: skip the current track
- `/stop`: stop playback and clear the queue
- `/queue`: show what's playing and what's next

### TODO
~~Join channels when commanded to do so~~  
~~Leave channels when commanded to do so~~  
~~Play audio from YouTube links~~  
~~Pause audio playback~~  
~~Resume audio playback~~  
~~Stop audio playback~~  
~~Skip current audio track~~  
~~Queue audio tracks~~  
~~Display current queue of audio tracks~~  
Moderation commands (kick, ban, mute, etc.)  
TTS support

### Maybe TODO
AI API integration for chat responses