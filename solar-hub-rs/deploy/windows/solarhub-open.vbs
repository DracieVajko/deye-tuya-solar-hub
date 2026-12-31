' Solar Hub - opens the dashboard. Starts the hub in the tray first if it is
' not answering yet (the tray helper is single-instance, so this is safe).
Option Explicit
Dim sh, fso, dir, url, i, ok
Set sh = CreateObject("WScript.Shell")
Set fso = CreateObject("Scripting.FileSystemObject")
dir = fso.GetParentFolderName(WScript.ScriptFullName)
url = "http://127.0.0.1:8787/"

Function HubUp()
    On Error Resume Next
    Dim http
    Set http = CreateObject("MSXML2.ServerXMLHTTP.6.0")
    http.setTimeouts 1000, 1000, 1000, 1000
    http.Open "GET", url & "api/v1/healthz", False
    http.Send
    HubUp = (Err.Number = 0 And http.Status = 200)
    On Error GoTo 0
End Function

If Not HubUp() Then
    If fso.FileExists(dir & "\solarhub-start.vbs") Then
        sh.Run "wscript.exe """ & dir & "\solarhub-start.vbs""", 0, False
    End If
    ok = False
    For i = 1 To 40
        WScript.Sleep 1000
        If HubUp() Then
            ok = True
            Exit For
        End If
    Next
End If
sh.Run url, 1, False
