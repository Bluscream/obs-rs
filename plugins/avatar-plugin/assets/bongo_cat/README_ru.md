# Bongo Cat Avatar Configuration

[English](README.md) | [Deutsch](README_de.md) | **Русский**

## Конфигурация

### avatar.json

Главный файл конфигурации: описывает весь аватар и служит входными данными для OBS-плагина:

```json
{
  "avatar": {
    "name": "Bongo Cat",
    "version": "1.0.0",
    "settings": {
      "default_mode": "keyboard",
      "canvas_width": 1280,
      "canvas_height": 768
    },
    "faces": { ... },
    "modes": { ... },
    "keybindings": { ... },
    "animation": { ... }
  }
}
```

**Основные секции:**

- `settings` - общие настройки
- `faces` - конфигурация выражений лица
- `modes` - список и настройки режимов
- `keybindings` - привязки клавиш
- `animation` - параметры анимации
- `rendering` - настройки рендеринга
- `audio` - настройки аудио-реактивности

### face/config.json

Привязка горячих клавиш к выражениям лица:

```json
{
  "HotKey": ["f1", "f2", "f3", "f4"],
  "FaceImageName": ["0.png", "1.png", "2.png", "3.png"]
}
```

**Поля:**

- `HotKey` - массив клавиш для переключения
- `FaceImageName` - соответствующие изображения

**Выражения:**

- F1 (0.png) - Нейтральное
- F2 (1.png) - Счастливое
- F3 (2.png) - Грустное
- F4 (3.png) - Удивленное

### mode/config.json

Список доступных режимов:

```json
{
  "ModelPath": ["standard", "keyboard", "feixue", "bilibiliduo", "mania"]
}
```

**Поля:**

- `ModelPath` - массив имён папок с режимами

### mode/{mode_name}/config.json

Конфигурация конкретного режима (например, `keyboard`):

```json
{
  "BackgroundImageName": "bg.png",
  "CatBackgroundImageName": "catbg.png",

  "HasModel": true,
  "CatModelPath": "model/cat",

  "KeysImagePath": "keyboard",
  "KeysImageName": ["0.png", "1.png", "2.png", ...],
  "KeyUse": ["lctrl", "lshift", "r", "down", "right", "left", "up"],

  "ModelHasLeftHandModel": false,
  "LeftHandImagePath": "lefthand",
  "LeftHandUpImageName": "leftup.png",
  "LeftHandImageName": ["0.png", "1.png", "2.png"],

  "ModelHasRightHandModel": false,
  "RightHandImagePath": "righthand",
  "RightHandUpImageName": "rightup.png",
  "RightHandImageName": ["0.png", "1.png", "2.png", "3.png"]
}
```

**Секции:**

#### Фоны

- `BackgroundImageName` - основной фон
- `CatBackgroundImageName` - фон с котом

#### Live2D модель (опционально)

- `HasModel` - использовать ли Live2D модель
- `CatModelPath` - путь к модели

#### Клавиши

- `KeysImagePath` - папка с изображениями клавиш
- `KeysImageName` - список файлов изображений
- `KeyUse` - привязка к клавишам клавиатуры

#### Левая рука

- `ModelHasLeftHandModel` - использовать ли Live2D (обычно false)
- `LeftHandImagePath` - папка с анимацией
- `LeftHandUpImageName` - рука в поднятом состоянии
- `LeftHandImageName` - кадры анимации нажатия

#### Правая рука

- `ModelHasRightHandModel` - использовать ли Live2D
- `RightHandImagePath` - папка с анимацией
- `RightHandUpImageName` - рука в поднятом состоянии
- `RightHandImageName` - кадры анимации нажатия

## 🎮 Привязки клавиш

> [!NOTE]
> Выражения лица переключаются клавишами из `face/config.json` (F1–F4), а также цифровыми
> клавишами 1–4; 0 или Escape сбрасывает лицо. Переключение режимов клавишами 1–5 пока
> не реализовано в плагине.

### Выражения лица

| Клавиша | Выражение   | Файл  |
| ------- | ----------- | ----- |
| F1      | Нейтральное | 0.png |
| F2      | Счастливое  | 1.png |
| F3      | Грустное    | 2.png |
| F4      | Удивленное  | 3.png |

### Переключение режимов

| Клавиша | Режим        |
| ------- | ------------ |
| 1       | Keyboard     |
| 2       | Standard     |
| 3       | Feixue       |
| 4       | Bilibili Duo |
| 5       | Mania        |

### Действия в режиме Keyboard

| Клавиша | Действие       | Изображение    |
| ------- | -------------- | -------------- |
| lctrl   | Клавиша 0      | keyboard/0.png |
| lshift  | Клавиша 1      | keyboard/1.png |
| r       | Клавиша 2      | keyboard/2.png |
| down    | Стрелка вниз   | keyboard/3.png |
| right   | Стрелка вправо | keyboard/4.png |
| left    | Стрелка влево  | keyboard/5.png |
| up      | Стрелка вверх  | keyboard/6.png |

## 🎨 Создание своих конфигураций

### Добавление нового выражения лица

1. Создайте PNG файл (например, `4.png`)
2. Поместите в `face/`
3. Обновите `face/config.json`:

```json
{
  "HotKey": ["f1", "f2", "f3", "f4", "f5"],
  "FaceImageName": ["0.png", "1.png", "2.png", "3.png", "4.png"]
}
```

### Создание нового режима

1. Создайте папку `mode/my_mode/`
2. Добавьте необходимые ресурсы:
   - `bg.png` - фон
   - `catbg.png` - фон с котом
   - `lefthand/` - папка с анимацией
   - `righthand/` - папка с анимацией
3. Создайте `config.json`:

```json
{
  "BackgroundImageName": "bg.png",
  "CatBackgroundImageName": "catbg.png",
  "HasModel": false,
  "LeftHandImagePath": "lefthand",
  "LeftHandUpImageName": "leftup.png",
  "LeftHandImageName": ["0.png", "1.png"],
  "RightHandImagePath": "righthand",
  "RightHandUpImageName": "rightup.png",
  "RightHandImageName": ["0.png", "1.png"]
}
```

4. Добавьте в `mode/config.json`:

```json
{
  "ModelPath": [
    "standard",
    "keyboard",
    "my_mode" // ← новый режим
  ]
}
```

## 📐 Требования к изображениям

### Общие

- **Формат**: PNG с альфа-каналом
- **Цветовой режим**: RGBA
- **Прозрачность**: Требуется для корректного наложения

### Рекомендуемые размеры

#### Фоны

- `bg.png`: 1280x768 или больше
- `catbg.png`: 1280x768 или больше

#### Выражения лица

- Размер: ~400x400px
- Позиция: Центрировано на голове кота

#### Руки

- Размер: ~300x400px
- Точка вращения: У основания (плечо)

#### Клавиши

- Размер: ~150x150px
- Прозрачный фон обязателен

## 🔧 Использование в коде

### Загрузка через loader

```rust
use crate::loader::Avatar;
use std::path::Path;

// Загрузить аватар
let avatar = Avatar::load_from_file(Path::new("./assets/bongo_cat"))?;
// или с настройками из avatar.json:
// let avatar = Avatar::load_from_config(Path::new("./assets/bongo_cat/avatar.json"))?;

// Получить режим
let keyboard = avatar.get_mode("keyboard").unwrap();

// Получить выражение
let happy_face = avatar.get_face_by_key("f2").unwrap();
```

### Обработка событий

```rust
// Нажатие F2 - сменить на счастливое лицо
if key == "f2" {
    if let Some(face) = avatar.get_face_by_key("f2") {
        // Отобразить face.data
    }
}

// Нажатие клавиши - анимация
if let Some(mode) = avatar.get_mode("keyboard") {
    if let Some(key_img) = mode.key_images.get("lctrl") {
        // Показать нажатие клавиши
    }
}
```

## 📝 Примечания

- Все пути в конфигах относительны к папке аватара
- Порядок элементов в массивах важен (индексы соответствуют друг другу)
- Live2D модели опциональны, можно использовать только PNG
- Для лучшей производительности используйте оптимизированные PNG

## 🔗 Связанное

- [loader.rs](../../src/loader.rs) - API загрузчика
- [avatar.json](avatar.json) - Главная конфигурация
- Reference: [Bongobs Cat Plugin](https://github.com/a1928370421/Bongobs-Cat-Plugin)
