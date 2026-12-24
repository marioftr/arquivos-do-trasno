; Arquivos do Trasno: idioma do instalador e limpeza ao desinstalar.
;
; Idioma: o instalador pregunta o idioma ao instalar por primeira vez e ofrece o galego de entrada, aínda que Windows estea
; noutro idioma (por defecto NSIS propón o do sistema). Despois lembra o escollido (rexistro de Tauri) e non volve preguntar,
; tamén nas actualizacións. A app le a escolla en HKCU\Software\gal.trasno.estudio para abrirse no mesmo idioma.
!define MUI_LANGDLL_WINDOWTITLE "Arquivos do Trasno"
!define MUI_LANGDLL_INFO "Idioma · Idioma · Language"
!macroundef MUI_LANGDLL_DISPLAY
!macro MUI_LANGDLL_DISPLAY
  !insertmacro MUI_LANGDLL_VARIABLES
  !insertmacro MUI_DEFAULT MUI_LANGDLL_WINDOWTITLE "Installer Language"
  !insertmacro MUI_DEFAULT MUI_LANGDLL_INFO "Please select a language."
  ReadRegStr $mui.LangDLL.RegistryLanguage "${MUI_LANGDLL_REGISTRY_ROOT}" "${MUI_LANGDLL_REGISTRY_KEY}" "${MUI_LANGDLL_REGISTRY_VALUENAME}"
  ${If} $mui.LangDLL.RegistryLanguage != ""
    StrCpy $LANGUAGE $mui.LangDLL.RegistryLanguage
  ${Else}
    StrCpy $LANGUAGE 1110 ; galego
    ${IfNot} ${Silent}
      LangDLL::LangDialog "${MUI_LANGDLL_WINDOWTITLE}" "${MUI_LANGDLL_INFO}" AC ${MUI_LANGDLL_LANGUAGES_CP} ""
      Pop $LANGUAGE
      ${If} $LANGUAGE == "cancel"
        Abort
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode != 1
    ${If} $LANGUAGE == 1034
    ${OrIf} $LANGUAGE == 3082
      WriteRegStr HKCU "Software\gal.trasno.estudio" "Language" "es"
    ${ElseIf} $LANGUAGE == 1033
      WriteRegStr HKCU "Software\gal.trasno.estudio" "Language" "en"
    ${Else}
      WriteRegStr HKCU "Software\gal.trasno.estudio" "Language" "gl"
    ${EndIf}
  ${EndIf}
!macroend

; O menú do clic dereito do Explorador vive no rexistro do usuario (HKCU); quítase ao desinstalar,
; pero non cando só se está actualizando a app (o instalador novo volve poñer o mesmo programa).
; A caixa «Borrar os datos da aplicación» do desinstalador decide se tamén se borran os datos propios.

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode != 1
    DeleteRegKey HKCU "Software\gal.trasno.estudio"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.png\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.jpg\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.jpeg\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.gif\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.bmp\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.ico\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.tiff\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.tif\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.webp\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.tga\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.qoi\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mp3\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.wav\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flac\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.ogg\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.opus\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.m4a\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.aac\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.wma\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.aiff\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mp4\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mkv\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mov\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.avi\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.webm\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flv\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.wmv\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mpg\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mpeg\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.txt\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.md\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.csv\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.json\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.xml\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.log\shell\ArquivosDoTrasno"
    DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\ArquivosDoTrasno"
    ${If} $DeleteAppDataCheckboxState == 1
      ; rexistro de procesos e historial
      RMDir /r "$LOCALAPPDATA\ArquivosDoTrasno"
    ${EndIf}
  ${EndIf}
!macroend
