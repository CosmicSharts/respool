@echo off
setlocal
set "to=%LOCALAPPDATA%\Programs\Respool"
del "%APPDATA%\Microsoft\Windows\Start Menu\Programs\Respool.lnk" 2>nul
del "%to%\Respool.exe" "%to%\tools\ffmpeg.exe" "%to%\tools\ffprobe.exe" "%to%\tools\restore.exe" "%to%\*.txt" 2>nul
rmdir "%to%\tools" 2>nul
echo Respool was removed. Your films stay where they are, and your list of tapes is still in %APPDATA%\Respool.
pause
