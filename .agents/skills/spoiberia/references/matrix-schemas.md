# Esquemas de Matriz de Permisos (`matrix apply` / `matrix export`)

Referencia exacta basada en `src/importer.rs` y `src/models.rs` para generar o validar ficheros `.json` y `.csv` compatibles con `spoiberia matrix apply`.

---

## 1. Formato JSON (`Vec<MatrixFolderSpec>`)

Array JSON de objetos de carpeta. Campos admitidos y sus alias:

### Objeto de carpeta
| Campo principal | Alias aceptados | Tipo | Defecto | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `Library` | `library` | `string` | `"Documents"` | Nombre de la biblioteca de documentos |
| `RelativeFolderPath` | `relative_folder_path` | `string` | *(obligatorio)* | Ruta relativa dentro de la biblioteca (ej. `"01_Direccion/Confidencial"`) |
| `CopyParentRoles` | `copy_parent_roles` | `bool` | `false` | Copia permisos del padre al romper herencia |
| `ClearSubscopes` | `clear_subscopes` | `bool` | `false` | Restablece permisos únicos de subcarpetas hijas |
| `Permissions` | `permissions` | `array` | `[]` | Lista de asignaciones de rol para la carpeta |

### Objeto de permiso (`Permissions[]`)
| Campo principal | Alias aceptados | Tipo | Defecto | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `Principal` | `Group`, `principal` | `string` | *(obligatorio)* | Nombre del grupo SharePoint, UPN/email (`User`) o nombre/ID (`SecurityGroup`) |
| `PrincipalName` | `PrincipalDisplayName`, `principal_name` | `string \| null` | `null` | Nombre visible opcional |
| `PrincipalType` | `principal_type` | `string` | `"SharePointGroup"` | Valores válidos: `"SharePointGroup"`, `"User"`, `"SecurityGroup"` |
| `Role` | `role` | `string` | *(obligatorio)* | Nivel de permiso exacto del sitio (consúltalo con `spoiberia folders roles`) |
| `CreateGroupIfMissing` | `create_group_if_missing` | `bool` | `true` | Si `true` y `PrincipalType` es `"SharePointGroup"`, crea el grupo si no existe |

### Ejemplo JSON válido
```json
[
  {
    "Library": "Documentos",
    "RelativeFolderPath": "01_Direccion",
    "CopyParentRoles": false,
    "ClearSubscopes": false,
    "Permissions": [
      {
        "Group": "SPO_Direccion_Lectura",
        "PrincipalType": "SharePointGroup",
        "Role": "Read",
        "CreateGroupIfMissing": false
      },
      {
        "Group": "SPO_Direccion_Edicion",
        "PrincipalType": "SharePointGroup",
        "Role": "Edit",
        "CreateGroupIfMissing": true
      }
    ]
  },
  {
    "Library": "Documentos",
    "RelativeFolderPath": "01_Direccion/Confidencial",
    "CopyParentRoles": false,
    "ClearSubscopes": false,
    "Permissions": [
      {
        "Group": "SPO_Comite_Ejecutivo",
        "PrincipalType": "SharePointGroup",
        "Role": "Full Control",
        "CreateGroupIfMissing": true
      }
    ]
  }
]
```

---

## 2. Formato CSV (`CsvPermissionRow`)

Una fila por asignación `(carpeta, principal, rol)`. Las filas con el mismo `(Library, RelativeFolderPath)` se agrupan automáticamente.

### Columnas y alias aceptados
| Columna principal | Alias aceptados | Defecto | Descripción |
| :--- | :--- | :--- | :--- |
| `Library` | `library` | `"Documents"` | Nombre de la biblioteca |
| `RelativeFolderPath` | `relative_folder_path`, `FolderPath`, `Folder` | *(obligatorio)* | Ruta relativa de la carpeta |
| `CopyParentRoles` | `copy_parent_roles` | `false` | Booleano flexible |
| `ClearSubscopes` | `clear_subscopes` | `false` | Booleano flexible |
| `Principal` | `Group`, `principal`, `group` | *(obligatorio)* | Grupo, UPN o grupo de seguridad |
| `PrincipalDisplayName` | `PrincipalName`, `principal_display_name` | vacío | Nombre visible opcional |
| `PrincipalType` | `principal_type` | `"SharePointGroup"` | `"SharePointGroup"`, `"User"`, `"SecurityGroup"` |
| `Role` | `role`, `Permission` | *(obligatorio)* | Nivel de permiso exacto del sitio |
| `CreateGroupIfMissing` | `create_group_if_missing` | `"true"` | Booleano flexible |

- **Booleanos flexibles en CSV**: acepta `true`/`1`/`yes`/`si`/`sí` para verdadero y `false`/`0`/`no` para falso; si la celda queda vacía o tiene otro valor, usa el valor por defecto de ese campo.
- Si una fila tiene `Principal` o `Role` vacío, crea la carpeta (si `RelativeFolderPath` no está vacío) sin añadir esa asignación.

### Ejemplo CSV válido
```csv
Library,RelativeFolderPath,CopyParentRoles,ClearSubscopes,Group,Role,CreateGroupIfMissing
Documentos,01_Direccion,false,false,SPO_Direccion_Lectura,Read,false
Documentos,01_Direccion,false,false,SPO_Direccion_Edicion,Edit,true
Documentos,01_Direccion/Confidencial,false,false,SPO_Comite_Ejecutivo,Full Control,true
Documentos,02_Ingenieria,false,false,SPO_Ingenieria_Colaboradores,Contribute,true
```

---

## 3. Reglas de procesamiento importantes

1. **Detección de formato**: si el archivo termina en `.json` o su contenido (tras espacios iniciales) empieza por `[`, se parsea como JSON; en caso contrario se parsea como CSV.
2. **Ordenación *top-down***: `spoiberia` ordena las carpetas por biblioteca y profundidad de ruta para crear y configurar siempre las carpetas padre antes que las subcarpetas.
3. **Comportamiento de `--library <LIB>` en `matrix apply`**: solo sustituye la biblioteca cuando la entrada de la matriz tiene `Library` vacío o igual a `"Documents"` (sin distinguir mayúsculas/minúsculas). Si la matriz especifica otra biblioteca explícita (ej. `"Documentos"` o `"Contratos"`), se respeta la del archivo.
4. **Validación de rutas**: se recortan las barras `/` iniciales/finales; si `RelativeFolderPath` queda vacío en CSV se ignora la fila; cualquier ruta con `..` o byte NUL provoca error.
5. **Creación implícita de grupos**: `CreateGroupIfMissing` es `true` por defecto tanto en JSON como en CSV. Fíjalo explícitamente a `false` cuando referencies grupos existentes para evitar crear grupos duplicados por un error tipográfico.
6. **Plantilla desde estado real (`matrix export`)**: `spoiberia matrix export --site <URL> --library <LIB> --out ./plantilla.json` (o `.csv`) exporta todas las carpetas con permisos únicos de esa biblioteca según la extensión de `--out`. Úsalo como punto de partida antes de editar matrices masivas.
