@echo off
rem fall2ash: start the installed Freefall brain with Gemini (OpenRouter) for
rem planning and Groq Whisper for voice. Keys are asked each time and never saved.
setlocal
if "%OPENROUTER_API_KEY%"=="" set /p OPENROUTER_API_KEY=Paste your OpenRouter key and press Enter: 
if "%OPENAI_COMPATIBLE_API_KEY%"=="" set /p OPENAI_COMPATIBLE_API_KEY=Paste your Groq key and press Enter: 
set FREEFALL_OPENAI_COMPATIBLE_BASE_URL=https://api.groq.com/openai/v1
cls
echo Starting the brain: planner Gemini via OpenRouter, voice Groq Whisper.
cd /d "C:\Program Files\Freefall"
call freefall-brain.cmd --provider openrouter:google/gemini-3.1-flash-lite --decider local --stt openai-compatible:whisper-large-v3-turbo --runs-dir "%USERPROFILE%\freefall-runs"
endlocal
