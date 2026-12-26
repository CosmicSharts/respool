@echo off
rem Puts Respool into your own user folder. Needs no administrator.
setlocal
set "to=%LOCALAPPDATA%\Programs\Respool"
mkdir "%to%\tools" 2>nul
copy /y "%~dp0Respool.exe" "%to%\" >nul || goto bad
copy /y "%~dp0tools\*" "%to%\tools\" >nul || goto bad
copy /y "%~dp0*.txt" "%to%\" >nul
copy /y "%~dp0Remove Respool.cmd" "%to%\" >nul
powershell -NoProfile -ExecutionPolicy Bypass -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Programs')+'\Respool.lnk'); $s.TargetPath=$env:LOCALAPPDATA+'\Programs\Respool\Respool.exe'; $s.Save()"
echo Respool is in the Start menu now.
pause
exit /b
:bad
echo Respool could not be copied. Is it running, or is the disk full? Close it and try again.
pause
