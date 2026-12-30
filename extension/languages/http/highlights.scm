; ============================================================
; Request line
; ============================================================

; HTTP method (GET, POST, PUT, DELETE, ...)
(method) @keyword

; Full URL node — подсветим как строку-путь
(target_url) @string.special.url

; HTTP version (HTTP/1.1, HTTP/2, ...)
(http_version) @constant

; ============================================================
; Headers
; ============================================================

; Имя заголовка (Content-Type, Authorization, ...)
(header name: (header_entity) @property)

; Значение заголовка
(header value: (value) @string)

; ============================================================
; Variables  {{variableName}}
; ============================================================

; Двойные фигурные скобки
["{{" "}}"] @punctuation.special

; Имя переменной внутри {{ }}
(variable name: (identifier) @variable)

; ============================================================
; Variable declarations  @varName = value
; ============================================================

; @ перед именем переменной
"@" @punctuation.special

; Имя объявляемой переменной
(variable_declaration name: (identifier) @variable.declaration)

; Значение переменной
(variable_declaration value: (value) @string)

; ============================================================
; Request separator  ###
; ============================================================

(request_separator) @punctuation.delimiter

; Текст-комментарий после ### используется как заголовок секции
(request_separator value: (value) @comment.doc)

; ============================================================
; Scripts  {% ... %}
; ============================================================

["{%" "%}"] @punctuation.special

(script) @embedded

; ============================================================
; Bodies
; ============================================================

; JSON-тело
(json_body) @embedded

; XML-тело
(xml_body) @embedded

; GraphQL-тело
(graphql_data) @embedded

; Путь к внешнему файлу тела (<  ./file.json)
(external_body path: (path) @string.special.path)

; Имя поля multipart-формы
(external_body name: (identifier) @property)

; Разделитель multipart  --boundary
"--" @punctuation.delimiter

; Путь перенаправления ответа  >> ./response.json
(res_redirect path: (path) @string.special.path)

; ============================================================
; Response (для файлов с сохранёнными ответами)
; ============================================================

(status_code) @number

(status_text) @string

; ============================================================
; Comments
; ============================================================

; Обычный комментарий (#  или //)
(comment) @comment

; Значение комментария с именем секции (@name)
(comment name: (identifier) @comment.doc)
